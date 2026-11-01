// framework/guardrail.mjs
// Static verification gatekeeper:
// 1. Protects src/leafs/*, framework/*, and gleam.toml via SHA-256 lockfile.
// 2. Enforces 0-@external, 0-todo/panic/let-assert, and strict import rules in src/app/*.gleam.
// 3. Verifies AGENTS.md Rosetta Stone code blocks are compiled in test/app_bench_test.gleam.
// 4. Runs `gleam build --warnings-as-errors`.

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { execSync } from "node:child_process";

const APP_DIR = path.resolve("src/app");
const LEAFS_DIR = path.resolve("src/leafs");
const LOCK_PATH = path.resolve("framework/platform-lock.json");

const PROTECTED_PATHS = [
  "gleam.toml",
  "framework/server.mjs",
  "framework/cli.mjs",
  "framework/template/router.gleam",
  "framework/template/e2e.test.mjs",
];

function sha256File(filePath) {
  const bytes = fs.readFileSync(filePath);
  return crypto.createHash("sha256").update(bytes).digest("hex");
}

function collectProtectedFiles() {
  const map = {};
  for (const rel of PROTECTED_PATHS) {
    const full = path.resolve(rel);
    if (fs.existsSync(full)) {
      map[rel] = sha256File(full);
    }
  }
  if (fs.existsSync(LEAFS_DIR)) {
    const leafFiles = fs.readdirSync(LEAFS_DIR).sort();
    for (const f of leafFiles) {
      const rel = path.join("src/leafs", f);
      const full = path.resolve(rel);
      if (fs.statSync(full).isFile()) {
        map[rel] = sha256File(full);
      }
    }
  }
  return map;
}

function stripCommentsAndStrings(line) {
  const withoutComment = line.replace(/\/\/.*$/, "");
  return withoutComment.replace(/"(?:\\.|[^"\\])*"/g, '""');
}

function getAllGleamFiles(dir) {
  let results = [];
  for (const file of fs.readdirSync(dir)) {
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

export function updateLock() {
  const map = collectProtectedFiles();
  fs.writeFileSync(LOCK_PATH, JSON.stringify(map, null, 2) + "\n", "utf8");
  console.log(`🔒 Updated ${path.relative(process.cwd(), LOCK_PATH)} (${Object.keys(map).length} protected files).`);
}

export function verify() {
  console.log("🔍 [Guardrail 1/4] Verifying protected platform & leafs integrity...");
  if (!fs.existsSync(LOCK_PATH)) {
    console.error("❌ Missing framework/platform-lock.json. Run: bun framework/guardrail.mjs --update-lock");
    process.exit(1);
  }

  const expectedLock = JSON.parse(fs.readFileSync(LOCK_PATH, "utf8"));
  const currentLock = collectProtectedFiles();
  const lockErrors = [];

  for (const [rel, hash] of Object.entries(expectedLock)) {
    if (!(rel in currentLock)) {
      lockErrors.push(`Protected file deleted: ${rel}`);
    } else if (currentLock[rel] !== hash) {
      lockErrors.push(`Protected file modified: ${rel} (Agents may only edit src/app/* and test/*)`);
    }
  }
  for (const rel of Object.keys(currentLock)) {
    if (!(rel in expectedLock)) {
      lockErrors.push(`Unauthorized file added to protected directory: ${rel}`);
    }
  }

  if (lockErrors.length > 0) {
    console.error("\n❌ PLATFORM INTEGRITY VIOLATION:");
    for (const e of lockErrors) {
      console.error(`   - ${e}`);
    }
    process.exit(1);
  }
  console.log(`✅ Platform integrity verified (${Object.keys(expectedLock).length} protected files untouched).`);

  console.log("\n🔍 [Guardrail 2/4] Checking purity rules in src/app/...");
  const appFiles = fs.existsSync(APP_DIR) ? getAllGleamFiles(APP_DIR) : [];
  const violations = [];

  for (const file of appFiles) {
    const relPath = path.relative(process.cwd(), file);
    const content = fs.readFileSync(file, "utf8");
    const lines = content.split("\n");

    for (let i = 0; i < lines.length; i++) {
      const cleaned = stripCommentsAndStrings(lines[i]);

      if (/@external\b/.test(cleaned)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_EXTERNAL",
          msg: "The '@external' annotation is forbidden in src/app/. Fix: Use capability functions from 'leafs/*' instead.",
        });
      }

      if (/\btodo\b/.test(cleaned) || /\bpanic\b/.test(cleaned)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_CRASH_KEYWORD",
          msg: "'todo' and 'panic' are forbidden in src/app/. Fix: Return a 'Result' or 'fx.done(http.json(500, ...))' instead.",
        });
      }

      if (/\blet\s+assert\b/.test(cleaned)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_LET_ASSERT",
          msg: "'let assert' can crash at runtime and is forbidden in src/app/. Fix: Use 'case ...' or 'use x <- result.try(...)' / 'use x <- fx.try(...)'.",
        });
      }

      const importMatch = cleaned.match(/^\s*import\s+([a-zA-Z0-9_\/]+)/);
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
  console.log(`✅ Purity verified: ${appFiles.length} file(s) scanned in src/app/ with zero violations.`);

  console.log("\n🔍 [Guardrail 3/4] Verifying AGENTS.md Rosetta Stone matches compiled test suite...");
  const agentsMd = fs.readFileSync(path.resolve("AGENTS.md"), "utf8");
  const testGleam = fs.readFileSync(path.resolve("test/app_bench_test.gleam"), "utf8");
  const requiredRosettaFns = [
    "pub fn score_task(task: Task) -> Int",
    "pub fn total_score(tasks: List(Task)) -> Int",
    "pub fn create_task(title: String) -> Task",
    "pub fn parse_input(raw: String) -> Result(Task, String)",
  ];
  for (const sig of requiredRosettaFns) {
    if (!agentsMd.includes(sig) || !testGleam.includes(sig)) {
      console.error(`❌ Rosetta Stone drift detected for signature: ${sig}`);
      process.exit(1);
    }
  }
  console.log("✅ Rosetta Stone examples verified in compiled test suite.");

  console.log("\n🔍 [Guardrail 4/4] Running compiler type & exhaustiveness check (gleam build --warnings-as-errors)...");
  try {
    execSync("gleam build --warnings-as-errors", { stdio: "inherit" });
    console.log("✅ Compiler type check passed with zero warnings and zero errors!");
    return true;
  } catch {
    console.error("\n❌ Compiler check failed. Fix the errors or warnings above.");
    process.exit(1);
  }
}

if (import.meta.main) {
  if (process.argv.includes("--update-lock")) {
    updateLock();
  } else {
    verify();
  }
}
