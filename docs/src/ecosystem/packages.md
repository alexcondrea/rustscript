# Packages & Standalone Builds

RustScript uses a minimal `rsc.toml` manifest with three package kinds:

- `kind = "app"` — Executable application or web service (`src/main.rsx`).
- `kind = "pure"` — **Pure `.rsx` library** guaranteed at compile time to perform **zero ambient I/O** (any `!Capability` declaration in a pure package is a compile error).
- `kind = "leaf"` — **Native Rust-crate Capability Leaf** compiled to a cached `.so`/`.dylib` and loaded in `<0.3ms`.

## Example `rsc.toml`

```toml
[package]
name = "my_app"
version = "0.1.0"
kind = "app"
entry = "src/main.rsx"

[dependencies]
badge_pkg = { path = "../badge_pkg" }
slug_leaf = { path = "../slug_leaf" }
# Git dependencies (with optional subpath & rev/branch):
# utils = { git = "https://github.com/org/repo.git", subpath = "packages/utils" }
```

Use a package by the name it has under `[dependencies]`:

```rust
use badge_pkg::{AcademicFormatter, Formatter}   // its types, by name
use slug_leaf::{Slug}                           // the capability of a native leaf

pub fn format_degree_badge(fmt: Formatter, title: String) -> String !Slug {
    let slug = Slug.slugify(title)
    badge_pkg::render_badge(fmt, title, slug)   // its functions, through the package
}
```

A package can have modules like a project: a folder of its `src/` is imported as `use badge_pkg/render` and called as `render::name(...)`. Only its `pub` functions and types are visible. See [Modules & `use`](../language/modules.md).

Every `use` line is checked: one that names no module of the project, no package of the manifest and no standard module (`std/sql`, ...) is a compile error, and so is `use std::fmt;` or `use decimal::Decimal`. Built-in types need no import. The names in the braces are checked as well: a type the package does not have, or declares without `pub`, is a compile error that lists its public types.

Add dependencies from the CLI:

```bash
rsc add badge_pkg --path ../badge_pkg
rsc add https://github.com/org/repo.git
```

## Single-Binary Production Builds (`rsc build`)

Bundle your `.rsx` app, all transitive pure packages, and prebuilt native Leafs into a single self-contained native binary:

```bash
rsc build -o ./my-server
./my-server
```

This makes deploying to Docker, Fly.io, Railway, or a bare Linux VM a single-file copy with no runtime installation required.
