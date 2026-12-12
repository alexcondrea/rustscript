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

### A Function Type Lists Its Effects

A function value carries its effects in its type: `fn(String) -> Bool !Fs`. It fits a function type only when the type lists all of them, otherwise a function without `!Fs` could read files by calling a value it was handed:

```rust,compile_fail
use std/fs::{Fs}

fn first(paths: List<String>, present: fn(String) -> Bool) -> String? {
    for path in paths {
        if present(path) {
            return Some(path)
        }
    }
    None
}

pub fn config() -> String? !Fs {
    first(["app.toml", "rsc.toml"], fn(path) { Fs.exists(path) })
}
```
<!-- error: this function uses capability `Fs`, which the function type `fn(String) -> Bool` does not allow -->

Write the effect into the parameter's type, `present: fn(String) -> Bool !Fs`, and `first` declares `!Fs` as it calls `present`. A function or method of a standard module or a capability method is different: its native code calls the function itself, so `paths.find(fn(path) { Fs.exists(path) })` or `Sql.transaction(fn() { ... })` asks the caller for the effects of the function.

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

### A Mock Replaces the Whole Capability

Inside `mock Fs { ... } in { ... }` nothing of `Fs` runs for real. A method the `mock` does not list fails the test where it is called, and nothing is written:

```text
  FAIL  only exists is mocked
        `Fs.write_text` is not mocked in this `mock Fs`; add an arm `write_text(...) => ...` to it
        at app.rsx:5:9
```

A `mock` inside the block of another `mock` of the same capability answers what it lists and leaves the rest to the outer one. The functions of a module (`http::json`, `crypto::hash`) are no capability methods and run as they are inside a `mock Http` or `mock Crypto`.

### A Transaction Runs Its Body

`Sql.transaction(body)` is structure, not an effect: inside `mock Sql { ... } in { ... }` it runs `body` directly, and the `Sql` calls of the body reach the arms of the `mock`. There is nothing to commit or roll back, so a `mock` has no `transaction` arm; writing one is a compile error (`` `transaction` is not an arm of `mock Sql`: the body runs against the arms of the methods it calls ``). A `Sql.transaction` inside the body is the same `Err` as in production.

```rust
use std/sql::{Sql, Error}
use std/list

fn rename(id: Int, name: String) -> Result<Int, Error> !Sql {
    Sql.transaction(fn() {
        Sql.execute("UPDATE item SET name = ? WHERE id = ?", [name, id])
    })
}

test "rename runs one update" {
    var statements: List<String> = []
    mock Sql {
        execute(sql, _) => {
            statements.push(sql)
            Ok(1)
        }
    } in {
        assert_eq(rename(1, "new")?, 1)
    }
    assert_eq(statements.len(), 1)
}
```

### An Arm Answers With the Type of the Call

An arm of a generic method such as `Sql.query<T>` is checked against the method as declared, where `T` can be anything. When the call runs, its answer is checked against the type the call asks for: an arm that answers `Ok([1, 2])` for `Sql.query<Degree>(...)` fails the test at the call with ``the `mock Sql` arm `query` answered `Ok([1, 2])`, but this call expects `Result<List<Degree>, Error>` `` instead of failing later where a field of a `Degree` is read.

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

A test that cannot run where it is run ends with `skip("reason")`: `rsc test` lists it as `SKIP` with the reason and counts it as skipped, not failed. `skip` is written only inside a `test`; nothing after it runs.

```rust
fn has_gpu() -> Bool {
    false
}

test "renders on the GPU" {
    if !has_gpu() {
        skip("no GPU on this machine")
    }
    assert(has_gpu())
}
```

`fuzz(seeds, check)` tries a function with many inputs. In plain `rsc test` it calls `check` once with every seed, a fast regression test. `rsc test --fuzz <text>` takes the one test whose name contains the text and calls `fuzz`, and calls `check` with inputs changed at random from the seeds until the time is up (`--fuzz-time 10s`, the default) or a call fails by a failed `assert` or a runtime error; what `check` returns is ignored. The inputs are `Bytes` or `String` (a changed `String` stays valid text); a function that takes another value is fuzzed through the text or bytes it is read from. `fuzz` is written only inside a `test`.

```rust
use std/text

fn shout(text: String) -> String {
    if text.contains("!!") {
        return "boom"
    }
    text
}

test "shout keeps the text" {
    fuzz(["hello", "a!b"], fn(text) {
        assert_eq(shout(text), text)
    })
}
```

```text
$ rsc test --fuzz shout --fuzz-seed 1
fuzzing `shout keeps the text` for 10s, seed 1 (repeat with --fuzz-seed 1)
  FAIL  shout keeps the text
        assertion failed: left != right
          left:  "boom"
          right: "!!"
        input: "!!" (2 characters)
        at main.rsx:12:9
        after 39 inputs; repeat with --fuzz-seed 1
```

The failing input is shrunk before it is shown: escaped, with its length (characters for a `String`, bytes with their hex for `Bytes`). Every run prints its seed first, and `--fuzz-seed` repeats a run. Only the first `fuzz` call of a test changes inputs; mocks and effects inside `check` behave as in any closure of the test.

### Coverage

`rsc test --cover` runs the tests as usual and then prints which statements of the project they ran: one line per source file, sorted by path, with the share of its statements that ran, the count, and the lines of the statements that did not run; then the total. `--cover` combines with `--filter`: only the selected tests count.

```text
coverage:
  src/main.rsx            57.1%  (4/7)  uncovered: 5-6, 14
  src/shapes/shapes.rsx  100.0%  (1/1)
  total                   62.5%  (5/8)
```

- A statement is every statement and the last expression of a block, and the body of every `match` arm; a statement over several lines is listed at its first line.
- A line is covered when any statement on it ran; `if ok { a } else { b }` written on one line lowers the share when one branch never runs but lists no uncovered line.
- A range runs from one uncovered statement line to the last: the lines between them hold no statement that ran, only uncovered ones or none at all (blank lines, `}`, a declaration, a `test` block).
- Only the project's own files count: not the standard modules, not its dependencies, not the code inside `test` blocks. A file without other statements is not listed.
- Without `--cover` nothing is recorded and the program runs exactly as before.

### Why This Matters

- Zero global monkey-patching (safe for parallel test execution).
- No flaky wall-clock or network calls in unit tests.
- A test that calls a function with `!Sql` mocks `Sql`: an unmocked capability call in a `test` is a compile error, so no test reaches a database by accident. The SQL itself is checked by running the program (`rsc run`, `rsc dev`), which opens a real SQLite database.
