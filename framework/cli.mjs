// framework/cli.mjs
// CLI utility to reset src/app/ to the clean starter template before an agent benchmark run.

import fs from "node:fs";
import path from "node:path";

const cmd = process.argv[2];

if (cmd === "reset-app") {
  const appDir = path.resolve("src/app");
  if (fs.existsSync(appDir)) {
    fs.rmSync(appDir, { recursive: true, force: true });
  }
  fs.mkdirSync(appDir, { recursive: true });
  fs.copyFileSync(
    path.resolve("framework/template/router.gleam"),
    path.resolve("src/app/router.gleam"),
  );
  fs.copyFileSync(
    path.resolve("framework/template/e2e.test.mjs"),
    path.resolve("test/e2e.test.mjs"),
  );
  console.log("✅ Reset src/app/ and test/e2e.test.mjs to clean starter template.");
} else {
  console.log("Usage: bun framework/cli.mjs reset-app");
  process.exit(1);
}
