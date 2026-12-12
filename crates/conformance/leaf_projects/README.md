# Native leafs used by the tests

Each folder with a `Cargo.toml` is a native leaf. The first test that loads
one builds it with `cargo build --release` into its own `target/`, or into
`CARGO_TARGET_DIR` when that is set.

- `text_leaf`: no capability. Plain functions in the root contract and in the
  module `words` (`contract/words.rsx`); `lookup` fails with an error of kind
  `NotFound`.
- `shop_leaf`: a capability and a plain function in the root contract, and a
  module `labels` with a type, a plain function and a capability of its own.
- `legacy_leaf`: one capability, exported by hand the way `export_leaf!` did
  before a library said which interface it speaks.

`text_app`, `shop_app` and `legacy_app` are the projects that use them.
