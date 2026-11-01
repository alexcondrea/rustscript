// framework/guardrail/check.mjs
// Hardened 4-stage static verification gatekeeper:
// 1. Verifies SHA-256 lockfile of all framework/* and framework/leafs/* files + app config.
// 2. Full-file state-machine tokenizer (handles multiline strings & comments) enforcing
//    zero @external, todo, panic, let assert, or unauthorized imports in <appDir>/src/app/.
// 3. Extracts the actual ```gleam code blocks from Section 2 of AGENTS.md and compiles
//    them with `gleam build --warnings-as-errors` so documentation can never teach broken code.
// 4. Runs `gleam build --warnings-as-errors` on the target application.

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { execSync } from "node:child_process";

const FRAMEWORK_DIR = path.resolve(import.meta.dir, "..");
const REPO_ROOT = path.resolve(FRAMEWORK_DIR, "..");
const LEAFS_PKG_DIR = path.join(FRAMEWORK_DIR, "leafs");
const LOCK_PATH = path.join(FRAMEWORK_DIR, "platform-lock.json");

function sha256File(filePath) {
  const bytes = fs.readFileSync(filePath);
  return crypto.createHash("sha256").update(bytes).digest("hex");
}

function walkTrackedFrameworkFiles(dir, baseDir, map = {}) {
  for (const entry of fs.readdirSync(dir).sort()) {
    if (entry === "build" || entry === "node_modules" || entry === ".git") {
      continue;
    }
    const full = path.join(dir, entry);
    const rel = path.relative(baseDir, full).split(path.sep).join("/");
    if (rel === "framework/platform-lock.json") continue;

    const stat = fs.statSync(full);
    if (stat.isDirectory()) {
      walkTrackedFrameworkFiles(full, baseDir, map);
    } else if (stat.isFile()) {
      map[rel] = sha256File(full);
    }
  }
  return map;
}

function collectProtectedFiles() {
  const map = walkTrackedFrameworkFiles(FRAMEWORK_DIR, REPO_ROOT);
  const rootProtected = ["AGENTS.md", "NORTH_STAR.md", "package.json"];
  for (const rel of rootProtected) {
    const full = path.join(REPO_ROOT, rel);
    if (fs.existsSync(full)) {
      map[rel] = sha256File(full);
    }
  }
  const appsDir = path.join(REPO_ROOT, "apps");
  if (fs.existsSync(appsDir)) {
    for (const appName of fs.readdirSync(appsDir).sort()) {
      for (const cfg of ["gleam.toml", "package.json", "bunfig.toml", "REQUIREMENTS.md"]) {
        const rel = `apps/${appName}/${cfg}`;
        const full = path.join(REPO_ROOT, rel);
        if (fs.existsSync(full)) {
          map[rel] = sha256File(full);
        }
      }
    }
  }
  return map;
}

// State-machine tokenizer that strips comments (// and /* */) and string literals ("...")
// including multi-line strings while preserving all newline characters for exact line numbers.
function stripCommentsAndStringsFullFile(source) {
  let out = "";
  let i = 0;
  const n = source.length;
  let state = "CODE"; // CODE | LINE_COMMENT | BLOCK_COMMENT | STRING
  let blockDepth = 0;

  while (i < n) {
    const ch = source[i];
    const next = i + 1 < n ? source[i + 1] : "";

    if (state === "CODE") {
      if (ch === "/" && next === "/") {
        state = "LINE_COMMENT";
        out += "  ";
        i += 2;
      } else if (ch === "/" && next === "*") {
        state = "BLOCK_COMMENT";
        blockDepth = 1;
        out += "  ";
        i += 2;
      } else if (ch === '"') {
        state = "STRING";
        out += '"';
        i += 1;
      } else {
        out += ch;
        i += 1;
      }
    } else if (state === "LINE_COMMENT") {
      if (ch === "\n") {
        state = "CODE";
        out += "\n";
      } else {
        out += " ";
      }
      i += 1;
    } else if (state === "BLOCK_COMMENT") {
      if (ch === "/" && next === "*") {
        blockDepth += 1;
        out += "  ";
        i += 2;
      } else if (ch === "*" && next === "/") {
        blockDepth -= 1;
        out += "  ";
        i += 2;
        if (blockDepth <= 0) state = "CODE";
      } else {
        out += ch === "\n" ? "\n" : " ";
        i += 1;
      }
    } else if (state === "STRING") {
      if (ch === "\\" && i + 1 < n) {
        out += next === "\n" ? " \n" : "  ";
        i += 2;
      } else if (ch === '"') {
        state = "CODE";
        out += '"';
        i += 1;
      } else {
        out += ch === "\n" ? "\n" : " ";
        i += 1;
      }
    }
  }
  return out;
}

function getAllGleamFiles(dir) {
  let results = [];
  if (!fs.existsSync(dir)) return results;
  for (const file of fs.readdirSync(dir).sort()) {
    const full = path.join(dir, file);
    const stat = fs.statSync(full);
    if (stat.isDirectory()) {
      results = results.concat(getAllGleamFiles(full));
    } else if (file.endsWith(".gleam")) {
      results.push(full);
    }
  }
  return results;
}

function extractRosettaGleamBlocks(agentsMdContent) {
  const sec2Start = agentsMdContent.indexOf("## 2. The 150-Line Rosetta Stone");
  const sec3Start = agentsMdContent.indexOf("## 3. Framework Leafs Reference");
  if (sec2Start === -1 || sec3Start === -1 || sec3Start <= sec2Start) {
    throw new Error("Could not locate Section 2 boundaries in AGENTS.md");
  }
  const section2 = agentsMdContent.slice(sec2Start, sec3Start);
  const regex = /```gleam\n([\s\S]*?)```/g;
  const blocks = [];
  let match;
  while ((match = regex.exec(section2)) !== null) {
    blocks.push(match[1]);
  }
  if (blocks.length < 2) {
    throw new Error("Expected at least 2 ```gleam code blocks in Section 2 of AGENTS.md");
  }
  return blocks.join("\n\n");
}

function verifyRosettaStoneCompiles() {
  const agentsPath = path.join(REPO_ROOT, "AGENTS.md");
  const agentsContent = fs.readFileSync(agentsPath, "utf8");
  const extractedCode = extractRosettaGleamBlocks(agentsContent);

  const tempModulePath = path.join(
    LEAFS_PKG_DIR,
    "src",
    "leafs",
    "rosetta_doc_check.gleam",
  );
  const header = [
    "// Auto-generated from AGENTS.md Section 2 to verify documentation compiles with 0 warnings",
    "import gleam/int",
    "import gleam/list",
    "import gleam/result",
    "import leafs/fx",
    "import leafs/http",
    "import leafs/json",
    "import leafs/sql",
    "",
  ].join("\n");

  try {
    fs.writeFileSync(tempModulePath, header + extractedCode + "\n", "utf8");
    execSync("gleam build --warnings-as-errors", {
      cwd: LEAFS_PKG_DIR,
      stdio: "inherit",
    });
  } finally {
    if (fs.existsSync(tempModulePath)) {
      fs.unlinkSync(tempModulePath);
    }
  }
}

export function updateLock() {
  const map = collectProtectedFiles();
  fs.writeFileSync(LOCK_PATH, JSON.stringify(map, null, 2) + "\n", "utf8");
  console.log(
    `🔒 Updated framework/platform-lock.json (${Object.keys(map).length} protected files).`,
  );
}

export function verify(targetAppDirArg) {
  const appDir = path.resolve(
    targetAppDirArg ?? path.join(REPO_ROOT, "apps", "fitboard"),
  );

  console.log("🔍 [Guardrail 1/4] Verifying protected framework & leafs lockfile...");
  if (!fs.existsSync(LOCK_PATH)) {
    console.error(
      "❌ Missing framework/platform-lock.json. Run: bun framework/guardrail/check.mjs --update-lock",
    );
    process.exit(1);
  }

  const expectedLock = JSON.parse(fs.readFileSync(LOCK_PATH, "utf8"));
  const currentLock = collectProtectedFiles();
  const lockErrors = [];

  for (const [rel, hash] of Object.entries(expectedLock)) {
    if (!(rel in currentLock)) {
      lockErrors.push(`Protected file deleted: ${rel}`);
    } else if (currentLock[rel] !== hash) {
      lockErrors.push(
        `Protected file modified: ${rel} (Agents may only edit src/app/* and test/* inside the app directory)`,
      );
    }
  }
  for (const rel of Object.keys(currentLock)) {
    if (!(rel in expectedLock)) {
      lockErrors.push(`Unauthorized file added to protected framework: ${rel}`);
    }
  }

  // Also ensure the app's src/ folder only contains the app/ directory
  const appSrcDir = path.join(appDir, "src");
  if (fs.existsSync(appSrcDir)) {
    for (const entry of fs.readdirSync(appSrcDir)) {
      if (entry !== "app") {
        lockErrors.push(
          `Unauthorized directory or file in ${path.relative(REPO_ROOT, path.join(appSrcDir, entry))}: all app code must live in src/app/`,
        );
      }
    }
  }

  if (lockErrors.length > 0) {
    console.error("\n❌ PLATFORM INTEGRITY VIOLATION:");
    for (const e of lockErrors) {
      console.error(`   - ${e}`);
    }
    process.exit(1);
  }
  console.log(
    `✅ Platform integrity verified (${Object.keys(expectedLock).length} protected files untouched).`,
  );

  console.log(
    `\n🔍 [Guardrail 2/4] Scanning purity rules in ${path.relative(REPO_ROOT, path.join(appDir, "src/app"))}/...`,
  );
  const appFiles = getAllGleamFiles(path.join(appDir, "src", "app"));
  const violations = [];

  for (const file of appFiles) {
    const relPath = path.relative(REPO_ROOT, file);
    const rawContent = fs.readFileSync(file, "utf8");
    const strippedContent = stripCommentsAndStringsFullFile(rawContent);
    const lines = strippedContent.split("\n");

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];

      if (/@external\b/.test(line)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_EXTERNAL",
          msg: "The '@external' annotation is forbidden in src/app/. Fix: Use capability functions from 'leafs/*' instead.",
        });
      }

      if (/\btodo\b/.test(line) || /\bpanic\b/.test(line)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_CRASH_KEYWORD",
          msg: "'todo' and 'panic' are forbidden in src/app/. Fix: Return a 'Result' or 'fx.done(http.json(500, ...))' instead.",
        });
      }

      if (/\blet\s+assert\b/.test(line)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_LET_ASSERT",
          msg: "'let assert' can crash at runtime and is forbidden in src/app/. Fix: Pattern-match with 'case ...' or unwrap with 'use x <- result.try(...)' / 'use x <- fx.try(...)'.",
        });
      }

      const importMatch = line.match(/^\s*import\s+([a-zA-Z0-9_\/]+)/);
      if (importMatch) {
        const mod = importMatch[1];
        const allowed =
          mod.startsWith("gleam/") ||
          mod.startsWith("leafs/") ||
          mod.startsWith("app/");
        if (!allowed) {
          violations.push({
            file: relPath,
            line: i + 1,
            rule: "FORBIDDEN_IMPORT",
            msg: `Importing '${mod}' is not allowed in src/app/. Fix: Only import 'gleam/*', 'leafs/*', or 'app/*'.`,
          });
        }
      }
    }
  }

  if (violations.length > 0) {
    console.error("\n❌ GUARDRAIL PURITY VIOLATION:");
    for (const v of violations) {
      console.error(`   ${v.file}:${v.line} [${v.rule}]: ${v.msg}`);
    }
    process.exit(1);
  }
  console.log(
    `✅ Purity verified: ${appFiles.length} file(s) scanned in src/app/ with zero violations.`,
  );

  console.log(
    "\n🔍 [Guardrail 3/4] Extracting & compiling AGENTS.md Rosetta Stone blocks...",
  );
  verifyRosettaStoneCompiles();
  console.log("✅ AGENTS.md Rosetta Stone code blocks compiled with zero warnings.");

  console.log(
    `\n🔍 [Guardrail 4/4] Compiling application (${path.relative(REPO_ROOT, appDir) || "."}) with --warnings-as-errors...`,
  );
  try {
    execSync("gleam build --warnings-as-errors", {
      cwd: appDir,
      stdio: "inherit",
    });
    console.log(
      "✅ Application compiler check passed with zero warnings and zero errors!",
    );
    return true;
  } catch {
    console.error("\n❌ Compiler check failed. Fix the errors or warnings above.");
    process.exit(1);
  }
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.includes("--update-lock")) {
    updateLock();
  } else {
    verify(args[0]);
  }
}
