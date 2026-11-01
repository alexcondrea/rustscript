// framework/cli.mjs
// Framework CLI: scaffolds a new pure Gleam + Leafs project (`bun framework/cli.mjs new apps/<name>`)
// or resets an existing app's src/app/ and test/ to the blank starter (`bun framework/cli.mjs reset apps/<name>`).

import fs from "node:fs";
import path from "node:path";

const FRAMEWORK_DIR = path.resolve(import.meta.dir);
const TEMPLATE_DIR = path.join(FRAMEWORK_DIR, "template");
const LEAFS_DIR = path.join(FRAMEWORK_DIR, "leafs");

function sanitizeAppName(raw) {
  return path
    .basename(raw)
    .toLowerCase()
    .replace(/[^a-z0-9_]/g, "_");
}

function scaffoldApp(targetDirArg, preserveFiles = []) {
  const targetDir = path.resolve(targetDirArg);
  const appName = sanitizeAppName(targetDir);

  const preserved = {};
  for (const rel of preserveFiles) {
    const p = path.join(targetDir, rel);
    if (fs.existsSync(p)) {
      preserved[rel] = fs.readFileSync(p);
    }
  }

  fs.mkdirSync(path.join(targetDir, "src", "app"), { recursive: true });
  fs.mkdirSync(path.join(targetDir, "test"), { recursive: true });

  const leafsRel = path.relative(targetDir, LEAFS_DIR).split(path.sep).join("/");
  const frameworkRel = path
    .relative(targetDir, FRAMEWORK_DIR)
    .split(path.sep)
    .join("/");
  const frameworkFromTestRel = path
    .relative(path.join(targetDir, "test"), FRAMEWORK_DIR)
    .split(path.sep)
    .join("/");

  const replaceVars = (str) =>
    str
      .replaceAll("__APP_NAME__", appName)
      .replaceAll("__LEAFS_REL_PATH__", leafsRel)
      .replaceAll("__FRAMEWORK_REL_PATH__", frameworkRel)
      .replaceAll("__FRAMEWORK_FROM_TEST_REL_PATH__", frameworkFromTestRel);

  const gleamTomlTpl = fs.readFileSync(
    path.join(TEMPLATE_DIR, "gleam.toml.tpl"),
    "utf8",
  );
  fs.writeFileSync(
    path.join(targetDir, "gleam.toml"),
    replaceVars(gleamTomlTpl),
  );

  const pkgJsonTpl = fs.readFileSync(
    path.join(TEMPLATE_DIR, "package.json.tpl"),
    "utf8",
  );
  fs.writeFileSync(
    path.join(targetDir, "package.json"),
    replaceVars(pkgJsonTpl),
  );

  fs.copyFileSync(
    path.join(TEMPLATE_DIR, "bunfig.toml"),
    path.join(targetDir, "bunfig.toml"),
  );

  fs.copyFileSync(
    path.join(TEMPLATE_DIR, "src", "app", "router.gleam"),
    path.join(targetDir, "src", "app", "router.gleam"),
  );

  const appTestTpl = fs.readFileSync(
    path.join(TEMPLATE_DIR, "test", "app_test.gleam.tpl"),
    "utf8",
  );
  fs.writeFileSync(
    path.join(targetDir, "test", `${appName}_test.gleam`),
    replaceVars(appTestTpl),
  );

  const e2eTpl = fs.readFileSync(
    path.join(TEMPLATE_DIR, "test", "e2e.test.mjs.tpl"),
    "utf8",
  );
  fs.writeFileSync(
    path.join(targetDir, "test", "e2e.test.mjs"),
    e2eTpl.replaceAll("__FRAMEWORK_REL_PATH__", frameworkFromTestRel),
  );

  for (const [rel, buf] of Object.entries(preserved)) {
    const dest = path.join(targetDir, rel);
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.writeFileSync(dest, buf);
  }

  console.log(
    `✅ Scaffolded Gleam + Leafs application '${appName}' at ${path.relative(process.cwd(), targetDir) || "."}`,
  );
}

const cmd = process.argv[2];
const targetArg = process.argv[3];

if ((cmd === "new" || cmd === "reset") && targetArg) {
  if (cmd === "reset") {
    const targetDir = path.resolve(targetArg);
    const srcApp = path.join(targetDir, "src", "app");
    const testDir = path.join(targetDir, "test");
    if (fs.existsSync(srcApp)) fs.rmSync(srcApp, { recursive: true, force: true });
    if (fs.existsSync(testDir)) fs.rmSync(testDir, { recursive: true, force: true });
  }
  scaffoldApp(targetArg, ["REQUIREMENTS.md", "AGENTS.md"]);
} else {
  console.log("Usage:\n  bun framework/cli.mjs new apps/<name>\n  bun framework/cli.mjs reset apps/<name>");
  process.exit(1);
}
