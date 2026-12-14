# Control Flow, Errors & Concurrency

## Optionals (`T?`) and `Result<T, E>`

- `T?` is the optional type (`Some(v)` / `None`). It is the only spelling: `Option<T>` is a compile error that says to write `T?`.
- Optional chaining: `user?.profile?.avatar_url`
- Null-coalescing: `user?.name ?? "Anonymous"`
- `T?` and `Result` have **no methods**. Test for a value with `value != None` (or `value == None`); every other case is `??`, `let Some(x) = value else { ... }`, `?` or `match`. For a `Result`: `match result { Ok(x) => x, Err(_) => fallback }`. Calling `unwrap_or`, `ok_or`, `is_some`, `is_ok`, `map`, ... is a compile error whose help shows what to write.
- Early-return error propagation: `?` unwraps `Ok(v)` or returns `Err(e)` from the enclosing function (or fails the test inside `test "..."`).
- A `Result` used as a statement must not be dropped silently: `Sql.execute(...)` on its own line is a compile error. Write `Sql.execute(...)?`, `match` on it, or `let _ = Sql.execute(...)` to discard it on purpose. The same holds for the last expression of a `test`: a test that ends in `risky()` is a compile error, `risky()?` fails the test on an `Err`.

## `let ... else`

Keep the happy path flat by unwrapping patterns early. The `else` block must diverge (`return`, `break`, or `continue`):

```rust
# use std/http::{Response, Error}
# fn find(raw_id: String) -> Result<Response, Error> {
let Some(id) = Int.parse(raw_id) else {
    return Ok(http::bad_request("invalid id"))
}
# Ok(http::json(id))
# }
```

## Exhaustive `match`

`match` is an expression and is verified for exhaustiveness at compile time. Supports literals, enums, tuples, list patterns, and guards (`Some(n) if n > 5 => ...`: a failing guard goes on with the next arm; a guard on a binding or `_` is an `if` instead):

```rust
# use std/http::{Method, Request, Response, Error}
# fn list_items() -> Result<Response, Error> { Ok(http::json([1])) }
# fn get_item(raw_id: String) -> Result<Response, Error> { Ok(http::json(raw_id)) }
# fn create_item(body: String) -> Result<Response, Error> { Ok(http::json(body)) }
# fn route(req: Request) -> Result<Response, Error> {
match (req.method, req.segments) {
    (Method::Get, ["items"]) => list_items(),
    (Method::Get, ["items", raw_id]) => get_item(raw_id),
    (Method::Post, ["items"]) => create_item(req.body),
    _ => Ok(http::not_found()),
}
# }
```

An arm that earlier arms without a guard already cover (a literal written twice, anything after `_` or a binding, a second `Some(..)`) can never match and is an error: remove it or move it above the arm that covers it. A guarded arm never makes a later arm unreachable.

## `for` Expressions (Comprehensions)

`for` is an expression: when its body ends with a value, it evaluates directly to `List<U>`, and `continue` skips an element cleanly:

```rust
# struct CartItem { sku: String, qty: Int }
# fn main() {
# let cart = [CartItem { sku: "A1", qty: 2 }]
let labels: List<String> = for item in cart {
    if item.qty <= 0 { continue }
    "${item.sku} x${item.qty}"
}
# println("${labels}")
# }
```

Lists and maps are looped over directly: there is no `.iter()` and no `.collect()`. `for (key, value) in totals { ... }` visits every key of a map with its value, in insertion order. When only one side is needed the other is `_`: `for (key, _) in totals`. `totals.keys()` and `totals.values()` are lists for other uses (`.len()`, `.join(",")`, `.sum()`), not something to loop over: `for key in totals.keys()` is a compile error that shows the pair loop.

`for` is the **only loop**: there is no `while` and no `loop`. Writing either is a compile error that names `for`.

## Ranges: Repeating n Times

`start..end` is the list of the `Int`s from `start` up to, **not including**, `end`. It is an ordinary `List<Int>` expression:

```rust
# fn main() {
for i in 0..3 { print("${i}") }               // 0, 1, 2
let doubled = for i in 0..3 {
    i * 2
} // [0, 2, 4]
# let items = ["a", "b"]
let indexes = 0..items.len()                  // every index of `items`
# println("${doubled} ${indexes}")
# }
```

- `start >= end` gives an empty list.
- `..` binds looser than arithmetic and tighter than comparison: `0..n - 1` is `0..(n - 1)`.
- One form only: `..=`, open ranges (`..n`, `0..`) and steps are compile errors. Write `start..end + 1` to include the end.
- A loop that ends on a condition: `for attempt in 0..max_attempts { if done { break } }`.
- `break` and `continue` belong to the `for` loop they are written in. Inside a closure they are a compile error ("`break` cannot leave a closure"): return a value from the closure and write `break` in the loop. A `for` loop written inside the closure body has its own `break`.
- `for i in a..b` builds no list. Anywhere else a range becomes a real list in memory (at most 10,000,000 elements, more is a runtime error).

## Run-time Errors and Habits From Other Languages

A run-time error (division by zero, an index out of bounds in `v[i] = x` or `cs[i].n = x`, a failed `requires` or `assert`, an `Int` or `Decimal` overflow) stops `rsc run` with `runtime error: <message> at file:line:col`: the place of the failing expression, for `requires` the line of the condition in the declaration.

A habit from another language is one error whose help names the form to write: `null` (use `None` with a `T?` type), `if x` on an `Int` (`if x != 0`), `===` (`==`), `.length` (`.len()`), `t.0` (`let (a, b) = t`), `1e300` (write the number out), `(x) => x + 1` (`fn(x) { x + 1 }`), `a ? 1 : 2` (`if a { 1 } else { 2 }`), `xs.map(...)` (`for x in xs { ... }`), `(Int?)?` (use a `Result` or an enum).

## `if` Without `else`, Comparing Functions

An `if` without `else` is a statement: its value is `()`. Written where a value is read (`let x = if c { 1 }`, an argument, a returned value, a field, the last line of a block whose value is read) it is a compile error, `` an `if` without `else` has no value ``, help: add `else { ... }`. A conditional child of an `<Html>` element (`${if show { <b>"x"</b> }}`) stays allowed.

A function is never equal to another. `==` and `!=` on functions, or on values that hold one (a struct, an enum or a list with a function inside), and a function type, or a type that holds one, as the key of a `Map` (in a type, a literal, `m[k]`, `remove`), as the argument of `contains` or `contains_key`, or as the key `group_by` returns, are compile errors, `` functions cannot be compared ``, help: compare the values the functions return. An interface value counts the same, since an implementer may hold a function: `a == b` on two `Named` values (or a `List<Named>`) is `` interface values cannot be compared ``, help: compare what a method of `Named` returns, as in `a.name() == b.name()`.

## Closures

Closures use `fn(args) { ... }` syntax (never `|args|`), and their `!Capability` requirements are inferred automatically:

```rust
# fn main() {
let doubled = for x in [1, 2, 3] {
    x * 2
}
let evens = for x in doubled {
    if x % 2 != 0 { continue }
    x
}
# println("${evens}")
# }
```

Closures capture values: they can read variables of the enclosing function, but cannot change them. `fn() { count += 1 }` on an outer `var count` is a compile error. Return the new value and assign it outside instead:

```rust
# fn main() {
var count = 0
let next = fn(value: Int) -> Int { value + 1 }
count = next(count)
# }
```

## Conditions on Arguments (`requires`)

A function or method says what its arguments must satisfy with `requires` lines after its signature, before the body. Each line is its own condition with its own message:

```rust
pub fn page(items: List<Int>, size: Int) -> Int
    requires size > 0 else "a page holds at least one item"
{
    items.len() / size
}
```

A condition is a `Bool` made only of the parameters of the function (`self` included), `const`s (`requires size <= MAX_PAGE`, folded like a literal), literals, `==` `!=` `<` `<=` `>` `>=` `&&` `||` `!` `+` `-` `*` `/` `%` `&` `|` `^` `<<` `>>`, parentheses, fields of parameters and `len()`. It calls nothing else, has no effect and no closure, and the message is a plain string literal. Anything else is an error at the declaration.

A call whose arguments are all constants, that is a literal, a negative number literal, an operator on constants, a list, map or struct literal of constants, or a name bound by a `let` whose value is a constant (`let n = 0`, then `divide(10, n)`; never a `var`), is checked when the program is checked. A call that breaks a condition is an error at the call, and the message of the declaration is its help:

```rust,compile_fail
# pub fn page(items: List<Int>, size: Int) -> Int
#     requires size > 0 else "a page holds at least one item"
# {
#     items.len() / size
# }
# fn main() {
println("${page([1, 2], 0)}")
# }
```
<!-- error: `page` requires `size > 0` -->

A `let` of a constant counts as one; a `var` never does, so a call with a `var` is checked when it runs:

```rust,compile_fail
# pub fn page(items: List<Int>, size: Int) -> Int
#     requires size > 0 else "a page holds at least one item"
# {
#     items.len() / size
# }
# fn main() {
let size = 0
println("${page([1, 2], size)}")
# }
```
<!-- error: `page` requires `size > 0` -->

Any other call is checked when it runs, before the body, and stops with the same text and the message: `` `page` requires `size > 0`: a page holds at least one item ``. The check belongs to the callee, so it holds however the function is called, through a closure value too. The standard modules declare their rules the same way: `text.split(sep)` has `requires sep != "" else ...`.

### On a capability or an interface

The methods of a `capability` and of an `interface` have `requires` lines too. Here the conditions belong to the declaration, because the code that answers the call is not known where it is made:

```rust
capability Store {
    fn save(key: String) -> Int
        requires key != "" else "a key names the entry"
}

interface Shape {
    fn scale(self, factor: Float) -> Float
        requires factor > 0.0 else "a factor is above zero"
}
```

- **A capability** checks its conditions at `Store.save(...)` before the call reaches whatever answers it: the leaf, or the arm of a `mock` in a test. A test that calls with a bad argument fails the same way as production, and an arm never sees an argument its capability refuses. An arm cannot have a `requires` line of its own: the conditions come from the capability.
- **An interface** passes its conditions to every `impl`. They are checked at a call through the interface type and at a call on a concrete type that implements it, at compile time for constants and when the call runs otherwise, however the method is reached. A method in `impl Shape for Circle` cannot have a `requires` line: one set of conditions holds for every implementation, so none is stronger or weaker than another.
- The conditions read the parameter names of the declaration, also for an `impl` that names its parameters differently.

## Recursion Depth

Calls nest at most 1000 deep; recursion through closures, methods and `concurrent` tasks counts too, and the limit holds in `rsc run`, `rsc test` and for every request of `Http.serve`. A deeper recursion stops with the runtime error `call depth exceeded 1000 nested calls in ...` instead of crashing the process. Write deep iterations as `for` loops or `.fold(...)`.

## Structured Concurrency (`concurrent`)

There is **no `async`/`await` function coloring**: a call that does I/O returns when it is done. Use `concurrent(...)` to fan out independent I/O calls in parallel, each on its own OS thread, and collect their results as a tuple:

```rust
# use std/sql::{Sql}
# use std/http::{Http, Error}
# struct User { id: Int, name: String }
# struct Dashboard { profile: User?, notifications: String }
pub fn load_dashboard(user_id: Int) -> Result<Dashboard, Error> !Sql, !Http {
    let (profile, notifications) = concurrent(
        fn() { Sql.query_optional<User>("SELECT * FROM users WHERE id = ?", [user_id]) },
        fn() { Http.get("https://api.internal/notifications/${user_id}") },
    )
    Ok(Dashboard { profile: profile?, notifications: notifications?.body_text() })
}
```

### A Pool over a List (`concurrent_each`)

`concurrent_each(items, limit, work)` calls `work` for every element of a list, at most `limit` calls at a time, and gives their results as a list in the order of the elements. It is the one way to run a pool of workers; there are no mutexes and no channels. The effects of `work` are required of the caller, a `mock` answers the calls of every task, and the tasks share the `var`s a handler changes, as for `concurrent`. A runtime error in one call ends the whole call once the running calls finish, and no further element is started. A limit below 1 is an error, at compile time when it is written down and at run time otherwise.

```rust
# use std/http::{Http, Error, Response}
pub fn fetch_all(urls: List<String>) -> List<Result<Response, Error>> !Http {
    concurrent_each(urls, 4, fn(url) { Http.get(url) })
}
```
