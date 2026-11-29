# Installation

## Prebuilt Binary (Linux & macOS)

Install the latest release binary into `~/.local/bin/rsc` with no Rust toolchain required:

```bash
curl -fsSL https://raw.githubusercontent.com/alexcondrea/rustscript/main/install.sh | sh
```

To install a specific release or custom directory:

```bash
RSC_VERSION=v0.3.0 RSC_INSTALL_DIR=/usr/local/bin \
  curl -fsSL https://raw.githubusercontent.com/alexcondrea/rustscript/main/install.sh | sh
```

Windows (`x86_64`) and platform `.tar.gz`/`.zip` archives with `SHA256SUMS.txt` are available on the [GitHub Releases](https://github.com/alexcondrea/rustscript/releases) page.

---

## From Source via Cargo

If you have Rust 1.85+ (Edition 2024) installed:

```bash
cargo install --git https://github.com/alexcondrea/rustscript rustscript-cli
```

Verify the installation:

```bash
rsc --help
```

---

## Editor Support (VS Code / Antigravity / Cursor)

The repository includes a first-party extension in [`editors/vscode-rustscript`](https://github.com/alexcondrea/rustscript/tree/main/editors/vscode-rustscript) providing:

- Full `.rsx` syntax highlighting (including `<Html>` tags and `${expr}` interpolation)
- Live diagnostics powered by `rsc check --json`
- 1-click Quick Fixes (`Ctrl+.`) for missing `!Capabilities`
- Hover & Go-to-Definition powered by `rsc symbols --json`
- Format-on-save via `rsc fmt --stdin`
