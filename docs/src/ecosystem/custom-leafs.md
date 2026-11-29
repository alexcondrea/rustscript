# Authoring Native Rust Leafs

When you need a Rust crate (Stripe, Postgres, image processing, PDF generation, etc.) that isn't in `std/*`, wrap it in a **Capability Leaf** (`kind = "leaf"`). RustScript compiles it once into a cached `.so`/`.dylib` and enforces its `!Capability` contract at compile time.

## 1. Directory Layout

```text
slug_leaf/
├── rsc.toml         # Declares kind = "leaf", capability name, and contract path
├── contract.rsx     # Pure RustScript signature file (seen by typeck & LLMs)
├── Cargo.toml       # Standard Rust cdylib crate depending on rsc-leaf-sdk
└── src/lib.rs       # Rust implementation using rsc_leaf_sdk::export_leaf!
```

## 2. `rsc.toml`

```toml
[package]
name = "slug_leaf"
version = "0.1.0"
kind = "leaf"

[leaf]
capability = "Slug"
contract = "contract.rsx"
```

## 3. `contract.rsx`

```rust
pub capability Slug {
    fn slugify(input: String) -> String
}
```

## 4. `Cargo.toml` & `src/lib.rs`

```toml
[package]
name = "slug_leaf"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
rsc-leaf-sdk = { git = "https://github.com/alexcondrea/rustscript" }
```

```rust
rsc_leaf_sdk::export_leaf!(|method, args| {
    match method {
        "slugify" => {
            let input = args.first().and_then(|v| v.as_str()).unwrap_or("");
            let slug = input
                .to_lowercase()
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '-' })
                .collect::<String>();
            Ok(rsc_leaf_sdk::serde_json::json!(slug))
        }
        other => Err(format!("unknown method: {other}")),
    }
});
```

## 5. Call It from `.rsx`

```rust
use slug_leaf::{Slug}

pub fn make_url(title: String) -> String !Slug {
    "/posts/${Slug.slugify(title)}"
}
```
