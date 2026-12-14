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
- `bytes_leaf`: plain functions over `LeafValue` (`value_functions`) that take
  and give `Bytes`, a struct and enums, and fail with `NotFound`; called over
  the wire.
- `bytes_json_leaf`: the same contract and package name, exported by hand the
  way `export_leaf!` did before the wire format (interface 2, JSON only).

`text_app`, `shop_app` and `legacy_app` are the projects that use them;
`bytes_app` and `bytes_json_app` run the same source against `bytes_leaf` and
`bytes_json_leaf`. Since the libraries rebuild only when their own crate
changes, remove their `target/` after a change of `rsc-leaf-sdk`.
