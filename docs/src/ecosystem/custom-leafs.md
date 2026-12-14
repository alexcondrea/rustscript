# Authoring Native Rust Leafs

When you need a Rust crate (Stripe, Postgres, image processing, PDF generation, etc.) that isn't in `std/*`, wrap it in a **leaf** (`kind = "leaf"`). A leaf is a package whose code is a Rust library: RustScript compiles it once into a cached `.so`/`.dylib` and checks every call against its contract at compile time.

A leaf offers two things:

- **Plain functions,** which are pure: same arguments, same answer, nothing touched. They are called through the module like the functions of every other package (`slug_leaf::slugify(title)`).
- **Capabilities,** whose methods have an effect (`Slug.unique(title)`). Their callers say so in the signature (`!Slug`), and a test replaces them with `mock`.

The repository's own `leafs/` folder holds the official leafs, built exactly this way: `archive` (gzip, zip, tar) and `crypto_pki` (more hashes, ciphers, keys and X.509). They are complete examples of a contract with types, enums, defaults and `requires`, a capability, `Invalid` errors, and tests that run an app against the leaf with `cargo test`.

## 1. Directory Layout

```text
slug_leaf/
├── rsc.toml         # kind = "leaf"
├── contract.rsx     # the root module: what the library offers, in RustScript
├── contract/        # optional: one contract file per further module
│   └── history.rsx  #   the module `slug_leaf/history`
├── Cargo.toml       # Rust cdylib crate depending on rsc-leaf-sdk
└── src/lib.rs       # Rust implementation using rsc_leaf_sdk::export_leaf!
```

## 2. `rsc.toml`

```toml
[package]
name = "slug_leaf"
version = "0.1.0"
kind = "leaf"
```

The `[leaf]` section is optional. Its keys: `contract` (the root contract, default `contract.rsx`), `crate_name` (when the library is not named like the package), `returns_result`, and `capability`, which names the capability of a leaf that has one and is checked against the contract.

## 3. `contract.rsx`

<!-- ignore: a contract.rsx, where a function may have no body; that is valid only in the contract of a native leaf, which needs a project -->
```rust,ignore
// A plain function: no body, the library implements it. It is pure.
pub fn slugify(title: String) -> String

// A capability: `unique` counts what it has seen, which is an effect.
pub capability Slug {
    fn unique(title: String) -> String
}
```

- **A function outside a capability cannot have an effect** (`!Slug`) and cannot have a type parameter. Both belong to a capability.
- **Every method of a capability has its effect** without saying so: a caller of `Slug.unique(...)` says `!Slug`, and writing `!Slug` on the method is an error. What only computes is declared outside the capability.
- **A function or a method of a capability can declare `requires` lines** after its signature, as in `fn unique(title: String) -> String requires title != "" else "a title"`. The compiler checks a call with constant arguments, and the call is checked when it runs before it reaches the library or, in a test, the arm of a `mock`, so the library never receives an argument its contract refuses and needs no check of its own. See [Conditions on Arguments](../language/control-flow-errors.md#conditions-on-arguments-requires).
- **Types** (`pub struct`, `pub enum`) are declared in the contract and imported by name where they are used.
- **`pub`** decides what leaves the contract, as for a folder of a `.rsx` package.
- **`Error`** (`pub struct Error { pub message: String }` in the contract) is the one type that leafs and the standard modules share: the standard `Error`, whose `kind` defaults to `ErrorKind::Internal`. An `Err(...)` of the library arrives as it, of kind `Internal` unless the library names another kind (see below).

A further module is a contract file of its own, named like the module:

<!-- ignore: a contract file of a native leaf, which needs a project -->
```rust,ignore
// contract/history.rsx  →  `use slug_leaf/history`, `history::count(...)`
pub struct Entry {
    pub slug: String,
    pub times: Int,
}

pub fn count(entries: List<Entry>) -> Int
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

<!-- ignore: Rust code of the leaf library, not RustScript -->
```rust,ignore
use rsc_leaf_sdk::serde_json::json;

rsc_leaf_sdk::export_leaf! {
    // Plain functions by name; one of a module is `module::name`.
    functions: |name, args| match name {
        "slugify" => Ok(json!(slugify(args))),
        "history::count" => Ok(json!(count(args))),
        other => Err(rsc_leaf_sdk::unknown_function(other)),
    },
    // Methods of the capabilities of the leaf.
    capabilities: |capability, method, args| match (capability, method) {
        ("Slug", "unique") => Ok(json!(unique(args))),
        _ => Err(rsc_leaf_sdk::unknown_method(capability, method)),
    },
}
```

Either part may be left out. Arguments arrive as JSON values (`serde_json::Value`) in the order of the signature, and the answer is JSON that `rsc` reads into the return type of the contract. `Err(message)` becomes an `Err(Error { message })` of kind `Internal` where the contract returns a `Result` (the message itself where the error type is `String`), and a runtime error otherwise. `Err(rsc_leaf_sdk::LeafError::not_found(message))` (also `invalid`, `conflict`, `internal`) gives the `Error` that kind, so that a route answers `404` for it as for a standard module; a `String` turns into a `LeafError` of kind `Internal` with `.into()` where one handler returns both. A library built before errors carried a kind keeps working: its errors are `Internal`.

### Bytes and `LeafValue`

A JSON handler gets a `Bytes` argument as an array of numbers. A leaf that works on bytes (images, archives, keys) writes `value_functions` and `value_capabilities` instead, whose handlers take and give `rsc_leaf_sdk::LeafValue`: the same shape as the JSON, with `Bytes` held as they are.

<!-- ignore: Rust code of the leaf library, not RustScript -->
```rust,ignore
use rsc_leaf_sdk::{LeafError, LeafValue};

rsc_leaf_sdk::export_leaf! {
    // `pub fn thumbnail(image: Bytes, width: Int) -> Result<Bytes, Error>`
    value_functions: |name, args| match name {
        "thumbnail" => {
            let image = args[0].as_bytes().ok_or("expected Bytes")?;
            let width = args[1].as_i64().unwrap_or(128);
            match resize(&image, width) {
                Ok(png) => Ok(LeafValue::Bytes(png)),
                Err(e) => Err(LeafError::invalid(e.to_string())),
            }
        }
        other => Err(rsc_leaf_sdk::unknown_function(other).into()),
    },
}
```

- **`as_bytes()`** borrows the bytes of the argument without a copy; `as_str`, `as_i64`, `as_f64`, `as_bool`, `as_list` and `get("field")` read the rest.
- **A struct** is a `LeafValue::Object` of its fields (`LeafValue::object([("size", LeafValue::Int(3))])`), **an enum without data** the name of its variant as a `String`, any other enum an `Object` with the variant under `"type"`. `Decimal`, `BigInt`, `DateTime`, `Date` and `Duration` are text as `json::encode` writes them, `None` and `()` are `Null`.
- **A leaf takes one of each pair:** `functions` or `value_functions`, `capabilities` or `value_capabilities`.

## 5. Call It from `.rsx`

<!-- ignore: imports the native leaf slug_leaf, which needs a project with a manifest -->
```rust,ignore
use slug_leaf::{Slug}

pub fn post_url(title: String) -> String {
    "/posts/${slug_leaf::slugify(title)}"
}

pub fn new_post_url(title: String) -> String !Slug {
    "/posts/${Slug.unique(title)}"
}

test "a new post gets the slug the capability answers" {
    mock Slug {
        unique(title) => "taken-${title}"
    } in {
        assert_eq(new_post_url("a"), "/posts/taken-a")
    }
}
```

- **`use slug_leaf`** (alone or with the names of its types in braces) makes `slug_leaf::` usable. A function is never imported by name.
- **A capability is imported by name in every file that uses it,** like a type: in a call, in a `!Slug` and in a `mock`.
- **A plain function is not mocked:** it is pure, so a test calls it as it is.

## 6. Rebuilding and Older Libraries

- **Where the library is looked for:** in `release/` of the target directory cargo uses, which is `target/` of the leaf unless `CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET_DIR` or `build.target-dir` of a `.cargo/config.toml` names another; after a build, where cargo says it put it.
- **A library in the target directory is rebuilt** when something it was built from is newer than it: the `Cargo.toml` or `Cargo.lock` of the leaf, a file under its `src/`, or a source file of a path dependency such as `rsc-leaf-sdk` (read from the `.d` file cargo writes next to the library). A library in `prebuilt/` is used as it is.
- **Interfaces:** a library says which interface of `rsc-leaf-sdk` it speaks. Interface 1 (a library built before plain functions existed) is called with the bare name of a method of its one capability; it keeps working for a contract with one capability and no plain functions. A contract with plain functions or more than one capability needs a library built against the current `rsc-leaf-sdk`; `rsc` says so instead of calling into the old one.
- **The wire:** `rsc` calls a library built with the current `rsc-leaf-sdk` in a compact binary format, where `Bytes` and `String` cross as raw blocks, whatever the handlers take. A library built before it is called with JSON as it was, unchanged; so is a library whose wire format this `rsc` does not know. Errors carry their kind either way.
- **The single-closure form** `export_leaf!(|method, args| ...)` still works for a leaf with one capability.
