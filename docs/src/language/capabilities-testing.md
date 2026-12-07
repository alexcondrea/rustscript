# Capabilities & Deterministic Testing

## Explicit `!Capabilities`

In RustScript, **every side effect is declared in the function signature** after the return type:

```rust
use std/sql::{Sql}
use std/http::{Http, Error}
use std/log::{Log}

pub struct User { pub id: Int, pub raw: String }

pub fn sync_user(id: Int) -> Result<User, Error> !Sql, !Http, !Log {
    Log.info("syncing user", { "id": "${id}" })
    let remote = Http.get("https://api.example.com/users/${id}")?
    Sql.execute("UPDATE users SET raw = ? WHERE id = ?", [remote.body_text(), id])?
    Ok(User { id: id, raw: remote.body_text() })
}
```

### A Call Says Whether It Has an Effect

A method of a capability touches the outside world: `Sql.execute(...)`, `Http.get(...)`, `Log.info(...)`. What a standard module does without an effect is a function of the module instead, called through it with `::` and without any `!`:

```rust
use std/http::{Request, Response}
use std/json

pub struct Task { pub id: Int, pub title: String }

pub fn echo(req: Request) -> Response {
    match json::decode<Task>(req.body) {
        Ok(task) => http::json(task, 201),
        Err(error) => http::bad_request(error.message),
    }
}
```

`Capability.method(...)` always has an effect, `module::function(...)` never does. Only a capability method is replaced with `mock`; a function is called as it is.

### Compiler Enforcement & `rsc fix`

- A function with **no `!` clause** is guaranteed **100% pure** (no DB, no network, no filesystem, no clock, no env, no randomness).
- If `fn a()` calls `fn b() !Sql`, then `a` must either declare `!Sql` or discharge `Sql` with a `mock Sql { ... } in { ... }` block.
- Missing capabilities produce actionable diagnostics with exact spans—and `rsc fix` automatically adds missing `!Capabilities` for you.

---

## Inline `test "..."` Blocks & `mock`

Tests live right alongside your code and run in milliseconds via `rsc test`. Inside a `test` block, you can use `?` directly and discharge any `!Capability` with `mock`:

```rust
use std/clock::{Clock}
use std/env::{Env}

pub fn build_banner() -> String !Clock, !Env {
    let env = Env.get("APP_ENV") ?? "dev"
    let ts = Clock.unix_ms()
    "[${env}] started at ${ts}"
}

test "banner is deterministic with mocked Clock and Env" {
    mock Env {
        get(key) => if key == "APP_ENV" { Some("prod") } else { None }
    }, Clock {
        unix_ms() => 1700000000000
    } in {
        assert_eq(build_banner(), "[prod] started at 1700000000000")
    }
}
```

### Counting and Recording Calls

A handler shares the `var`s of the function the `mock` is written in. What a handler changes is seen by the next call, by the block after `in`, and after the `mock`; this also holds when the calls come from `concurrent(...)` tasks. That is how a test checks how often a capability was called and with what:

```rust
# use std/sql::{Sql, Error}
# fn purge() -> Result<(), Error> !Sql {
#     Sql.execute("DELETE FROM a")?
#     Sql.execute("DELETE FROM b")?
#     Ok(())
# }
test "purge runs both statements" {
    var statements: List<String> = []
    mock Sql {
        execute(sql, _params) => {
            statements.push(sql)
            Ok(1)
        }
    } in {
        purge()?
    }
    assert_eq(statements, ["DELETE FROM a", "DELETE FROM b"])
}
```

A closure (`fn(x) { ... }`) still captures values and cannot change a variable of the enclosing function; only `mock` handlers share them.

### Mocks Never See Bad Arguments

A method of a capability can declare `requires` lines (see [Conditions on Arguments](control-flow-errors.md#conditions-on-arguments-requires)). They are checked at the call, before it reaches the leaf or the arm of a `mock`, so a test that calls with a bad argument fails the way production does, with the message of the capability, and the arm does not run:

```rust
capability Store {
    fn save(key: String) -> Int
        requires key != "" else "a key names the entry"
}

test "the arm counts the calls the capability accepts" {
    var saved = 0
    mock Store {
        save(_key) => {
            saved += 1
            saved
        }
    } in {
        let _ = Store.save("a")
        let _ = Store.save("b")
    }
    assert_eq(saved, 2)
}
```

An arm cannot have a `requires` line of its own: what the capability refuses is refused in every test too.

### Why This Matters

- Zero global monkey-patching (safe for parallel test execution).
- No flaky wall-clock or network calls in unit tests.
- Real in-memory SQLite (`:memory:`) can still be used for integration tests whenever you want full SQL fidelity.
