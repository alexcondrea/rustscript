# RustScript (`.rsx`) for VS Code & Antigravity

Zero-dependency language support for **RustScript** (`.rsx`): rich TextMate syntax highlighting, sub-millisecond live diagnostics via `rsc check --json`, test CodeLenses, and snippets.

## Quick Install (Symlink)

From the repository root, symlink directly into your extensions directory — no `npm install` or build step required:

```bash
# VS Code
ln -s "$(pwd)/editors/vscode-rustscript" ~/.vscode/extensions/rustscript-vscode

# Antigravity
ln -s "$(pwd)/editors/vscode-rustscript" ~/.antigravity/extensions/rustscript-vscode
```

Then reload the window (`Developer: Reload Window`).

*(If you package a `.vsix` with `vsce package`, you can also install via `code --install-extension rustscript-vscode-0.1.0.vsix`.)*

## Features

- **TextMate Grammar (`syntaxes/rustscript.tmLanguage.json`)**:
  - Capability annotations (`!Sql`, `!Http`, `!Fs`, `!Env`, `!Clock`, `!Crypto`, `!Proc`, `!Log`) highlighted distinctly on function signatures.
  - Inline `<Html>` tags, attributes, and `${ ... }` embedded expressions.
  - Triple-quoted `"""..."""` and `"..."` strings with `${ ... }` interpolation and escape sequences.
  - Exact `Decimal` literals (`19.99d`), `Int`/`Float`, types, `mock ... in`, `test`, `let ... else`, and optional/error operators (`?.`, `??`, `?`).
- **Live Sub-Millisecond Diagnostics**:
  - Runs `rsc check --json` on open, save, and while typing (150ms debounced via a temporary file so unsaved buffers typecheck live).
  - Surfaces `expected` / `found` types and copy-pasteable `help:` hints directly in hover tooltips.
  - Displays check latency and error count in the status bar (`$(check) rsc 0.5ms` / `$(error) rsc (N errors)`).
- **Test CodeLenses & Commands**:
  - `▶ Run RustScript Tests` CodeLens above every `test "..." {` block.
  - Commands: `RustScript: Typecheck Current File`, `RustScript: Run Tests in Current File`, `RustScript: Run main() in Current File`.
- **Snippets**: `fn`, `struct`, `enum`, `routes`, `test`, `mock`.

## Configuration

- `rustscript.rscPath`: Custom path to the `rsc` binary. If empty, auto-discovers `<workspace>/target/release/rsc`, `<workspace>/target/debug/rsc`, or `rsc` on `PATH`.
- `rustscript.checkOnType`: Enable/disable live typechecking while typing (default: `true`).
