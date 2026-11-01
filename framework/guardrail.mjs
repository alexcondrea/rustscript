// framework/guardrail.mjs
// Static verification gatekeeper: enforces 0-@external rule and gleam check.

import fs from "node:fs";
import path from "node:path";
import { execSync } from "node:child_process";

const APP_DIR = path.resolve("src/app");

export function verify() {
  console.log("🔍 [Guardrail 1/2] Checking purity rules in src/app/...");

  if (!fs.existsSync(APP_DIR)) {
    console.log("ℹ️  src/app/ does not exist yet (clean state).");
    return true;
  }

  const appFiles = getAllGleamFiles(APP_DIR);
  let violations = [];

  for (const file of appFiles) {
    const relPath = path.relative(process.cwd(), file);
    const content = fs.readFileSync(file, "utf8");
    const lines = content.split("\n");

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      // 1. Ban @external
      if (/^\s*@external/.test(line)) {
        violations.push({
          file: relPath,
          line: i + 1,
          rule: "FORBIDDEN_EXTERNAL",
          msg: "The '@external' annotation is strictly forbidden in application code. Use 'leafs/*' capability modules instead.",
        });
      }

      // 2. Ban raw foreign imports
      const importMatch = line.match(/^import\s+([a-zA-Z0-9_\/]+)/);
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
            msg: `Importing '${mod}' is not allowed in src/app. Only 'gleam/*', 'leafs/*', and 'app/*' can be imported.`,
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

  console.log(`✅ Purity verified: ${appFiles.length} files scanned in src/app/ with zero violations.`);

  console.log("\n🔍 [Guardrail 2/2] Running compiler type check (gleam build)...");
  try {
    execSync("gleam build", { stdio: "inherit" });
    console.log("✅ Compiler type check passed with zero errors!");
    return true;
  } catch (err) {
    console.error("\n❌ Compiler type check failed. Fix the errors above.");
    process.exit(1);
  }
}

function getAllGleamFiles(dir) {
  let results = [];
  const list = fs.readdirSync(dir);
  for (const file of list) {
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

if (import.meta.main) {
  verify();
}
