{
  "name": "__APP_NAME__",
  "version": "0.1.0",
  "scripts": {
    "build": "gleam build --warnings-as-errors",
    "check": "bun __FRAMEWORK_REL_PATH__/guardrail/check.mjs .",
    "dev": "gleam build --warnings-as-errors && bun __FRAMEWORK_REL_PATH__/runtime/server.mjs",
    "seed": "gleam build --warnings-as-errors && bun __FRAMEWORK_REL_PATH__/runtime/server.mjs seed",
    "test": "gleam test && bun test test/"
  }
}
