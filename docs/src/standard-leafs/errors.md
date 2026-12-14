# Errors (`std/errors`)

Every standard module and every leaf fails with the one `Error` (see [Overview](overview.md)). An error can carry the error it was caused by, so a function that adds what it was doing keeps what went wrong underneath; `std/errors` walks that chain.

## Wrapping an Error

`cause` is a field of `Error`, `None` unless a literal gives it. Wrapping is a struct literal that names the error it got:

```rust
use std/json::{Error, ErrorKind}

pub struct Config { pub port: Int }

fn load(raw: String) -> Result<Config, Error> {
    match json::decode<Config>(raw) {
        Ok(config) => Ok(config),
        Err(error) => Err(Error { message: "load config", kind: error.kind, cause: Some(error) }),
    }
}
```

- **The outer error decides.** `kind` is set again, so the wrapper picks it: pass on `error.kind`, or choose another one. `Http.serve` answers an `Err` of its handler by the kind and message of the outermost error and sends no cause to the client; its log gets the whole chain.
- **Interpolation writes the chain.** `"${error}"` is the messages from the outside in, joined by `": "`: ``load config: field `port`: expected Int, got "x"``. Inside a list, an `Err(...)` or a failed `assert_eq` an error is shown with every field, `kind` and `cause` included.
- **The cause is the field.** `error.cause` is the next error of the chain, `error.cause?.message` its message.
- **JSON holds the chain**: `json::encode` writes `cause` as an object or `null`, and `json::decode<Error>` of an object without `cause` gives `None`.

## `std/errors`

<!-- ignore: the contract of std/errors, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/errors::{Error, ErrorKind}

// Whether `error` or any error in its chain of causes has `kind`.
pub fn has_kind(error: Error, kind: ErrorKind) -> Bool
// The last error of the chain: the one that has no cause; `error` itself
// when it has none.
pub fn root(error: Error) -> Error
```

`has_kind` asks the question a caller decides on: was anything in the chain `NotFound`? `root` gives the error that started it, for a log line or a retry.

```rust
use std/json::{Error, ErrorKind}
use std/errors

fn describe(error: Error) -> String {
    if errors::has_kind(error, ErrorKind::Invalid) {
        "bad input: ${errors::root(error).message}"
    } else {
        "${error}"
    }
}
```

An error holds one cause, not a list of them: errors gathered from several tasks stay a `List<Error>` or a `List<Result<T, Error>>`.
