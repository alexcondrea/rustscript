# The leaf `archive`

gzip, zlib and deflate, and zip and tar archives as values in memory, for
RustScript apps. Its contract is `contract.rsx`; the documentation is the
section "The leaf `archive`" of `docs/src/standard-leafs/paths-and-archives.md`.

```toml
[dependencies]
archive = { path = "../rustscript/leafs/archive" }
```

`rsc` builds the native library with `cargo build --release` the first time a
project uses the leaf. `cargo test` here runs the unit tests and, through the
`rsc` in `RSC` or in the repository's `target/`, the `test` blocks of
`tests/app`.
