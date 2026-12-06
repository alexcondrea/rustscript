# Types, Values & Copy-on-Write

RustScript is **statically typed** with local type inference, **no implicit coercions**, and **no `null` or `undefined`**. A statement ends with its line: a `;` is an error, at the end of a line or between two statements, and so are two statements on one line.

## Built-in Primitives

| Type | Literals & Constructors | Notes |
| :--- | :--- | :--- |
| `Int` | `42`, `-7`, `Int.parse("42") -> Int?`, `Int.from_decimal(d)`, `Int.from_float(f)` | 64-bit signed integer; both conversions cut off the fraction |
| `Float` | `3.14`, `0.0`, `Float.parse(s) -> Float?`, `Float.from_int(n)`, `Float.from_decimal(d)` | 64-bit IEEE-754 float; `f.round()` is the nearest `Int` (halves away from zero), `f.floor()` the next `Int` down, `f.ceil()` the next `Int` up; a value that does not fit an `Int` is a runtime error |
| `Decimal` | `19.99d`, `0d`, `Decimal.from_int(n)`, `Decimal.parse(s) -> Decimal?` | Exact base-10 arithmetic (never drifts on money/billing); division truncates to 6 fractional digits (`10d / 3d == 3.333333d`); `d.round(2)` rounds half away from zero **and keeps 2 fractional digits** (`19.9d.round(2)` is `19.90`); `d.floor()` is the next `Int` down and `d.ceil()` the next `Int` up (a value that does not fit an `Int` is a runtime error) |
| `Bool` | `true`, `false` | Logical `&&`, `||`, `!` |
| `String` | `"hello ${name}"`, `"""..."""` | UTF-8 strings; `"""` strips common leading indentation automatically |
| `Bytes` | `Bytes.from_utf8(s)`, `bytes.to_utf8()` | Raw binary buffers (files, multipart uploads, crypto) |
| `DateTime` | `DateTime.parse("2026-11-28T12:00:00Z") -> DateTime?`, `DateTime.from_unix(sec)` | UTC timestamps; `parse` reads RFC 3339, `Z` or an offset like `+02:00` (converted to UTC, so `2026-01-02T03:04:05+02:00` is `2026-01-02T01:04:05Z`) |
| `Html` | `<div>"Hello"</div>` | XSS-safe HTML value (auto-escapes interpolated strings) |
| `Json` | `json::parse(raw)` | Dynamic JSON escape hatch |
| `()` | `()` | "No value": `-> Result<(), Error>`. A function that returns nothing needs no `->`. There is no `Unit` or `void` name |

`Int.parse`, `Float.parse` and `Decimal.parse` read plain numbers only: an optional `-`, digits and (not for `Int`) an optional `.digits`. Spaces, `+`, `_`, a `d` suffix, `"1."`, `".5"`, exponents, `"inf"` and `"NaN"` give `None`; call `.trim()` first when the text may carry spaces.

Numbers never convert silently and there is no `as` cast: every conversion is `Target.from_source(value)` as listed above. A `Float` becomes a `Decimal` through its text, `Decimal.parse("${f}")`, which returns a `Decimal?`. `amount.round(2)` is the one way to a money amount with two decimals; `places` goes from 0 to 18.

`%` on `Decimal` values is exact and takes the sign of the left operand (`7.5d % 2d` is `1.5`, `-7.5d % 2d` is `-1.5`); `% 0d` is the runtime error `division by zero`.

The digits of a `Decimal` without the point are at most `170141183460469231731687303715884105727` (39 digits, so every 38-digit number fits and some 39-digit ones do), and it has at most 255 fractional digits. A literal that needs more (`9999999999999999999999999999999999999999999d`) is a compile error that names the limit. An operation whose result needs more stops the program with a runtime error (`Decimal overflow in ...`); it never returns a wrong number. Comparisons work for every pair of values.

A value becomes text by interpolation, `"${count}"`; there is no `.to_string()` on numbers, `Bool` or `String`.

A string has these escapes: `\n`, `\r`, `\t`, `\"`, `\\`, `\u{e9}` (1 to 6 hex digits of a Unicode scalar value between braces; anything else is an error) and `\${` for a literal `${`.

```rust
# fn main() {
println("caf\u{e9} \u{1F600} \${not_interpolated}")
# }
```

Interpolating a tuple, list, map, struct, enum or optional prints it as a RustScript literal, with texts quoted and escaped: `(1, "a")`, `[1, 2]`, `{"a": 1}`, `Point { x: 1 }`, `Shape::Circle(1.5)`, `Some(1)`, `None`. An item of a loop over a map is a tuple, `("a", 1)`. A `Result` prints as `Ok(...)` or `Err(...)`.

`n.abs()`, `f.abs()` and `d.abs()` give a number without its sign and keep its type; `abs` of the smallest `Int`, or of the one `Decimal` that cannot be negated, is a runtime error. A minus binds looser than a method call, so `-5.abs()` would be `-(5.abs())`: it is an error that asks for `(-5).abs()` or `-(5.abs())`.

The base `String` has one method, `.len()` (characters). With `use std/text` a file also has `.is_empty()`, `.trim()`, `.to_upper()`, `.to_lower()`, `.contains(s)`, `.starts_with(s)`, `.ends_with(s)`, `.replace(from, to)`, `.split(sep)` and `.chars()`; see [Lists, Maps & Texts](../standard-leafs/lists-maps-and-texts.md).

- `text.chars()` is a `List<String>` with one one-character `String` per character (`"héllo".chars().len() == 5`). It is the one way through the characters: `for c in text.chars() { ... }`. `for c in text` is a compile error.
- `text.split(sep)` needs a non-empty separator; `split("")` is an error that points to `.chars()`.
- A part of a string: `let chars = text.chars()`, then `let part = for i in start..end { chars[i] ?? "" }` and `part.join("")`.

---

## Collections (Safe Indexing!)

Reading a `List<T>` or `Map<K, V>` by index **never panics**—it always returns an optional, `T?`. Writing out of bounds, `items[5] = 3` on a shorter list, is a runtime error.

### Changing an Element in Place

On a `var` (or in a `mut self` method), an element is a place that can be assigned: `cs[0].n = 5`, `cs[0].n += 1`, `m["a"][0] = 3`, `grid[1][2] = 7`, `p.items[0] = x`, and a `mut self` method of an element is called on it, `cs[0].inc()`. Reading `cs[0]` as a value is still the optional `C?`.

```rust
struct Counter {
    n: Int,
}

impl Counter {
    fn inc(mut self) {
        self.n += 1
    }
}

fn main() {
    var counters = [Counter { n: 1 }, Counter { n: 10 }]
    counters[0].n = 5
    counters[1].inc()

    var grid = [[0, 0], [0, 0]]
    grid[1][0] = 7

    var scores: Map<String, List<Int>> = { "ann": [1, 2] }
    scores["ann"][0] = 3
    println("${counters[0]?.n} ${counters[1]?.n} ${grid} ${scores}")
}
```

- **A missing element on the way is a run-time error**, never an insert: `index 5 is out of bounds for a list of length 2` and `key "a" is not in the map`, each followed by `at file:line:col`. Only the last step `m[k] = v` on a map adds a missing key, as before. `m[k] += 1` on a missing key stays the error that asks for a start value: `m[k] = (m[k] ?? 0) + 1`.
- **A `let` does not change its elements:** `cs[0].n = 5` on `let cs = ...` is the error "`cs` is a `let`, so its elements cannot change" (declare it with `var`).
- **An optional chain is read only:** `user?.name = x` is an error, and so is a `mut self` call through it (`user?.rename(x)`, `users[0]?.rename(x)`), whose change would be lost; read the value with `let Some(u) = user else { ... }`, change `u`, and write it back.
- **Copies stay apart:** `let b = a` and then `a[0].n = 5` leaves `b[0].n` as it was, for lists, maps, nested lists and values a closure captured.

### `List<T>`

```rust
# fn main() {
let nums = [1, 2, 3]
let first: Int? = nums[0]          // Some(1)
let missing: Int = nums[99] ?? 0   // 0

var mutable_list: List<String> = []
mutable_list.push("a")
mutable_list.push("b")
# println("${first} ${missing} ${mutable_list}")
# }
```

A range `start..end` is a `List<Int>` too (end not included): `0..3` is `[0, 1, 2]`. See [Control Flow](control-flow-errors.md).

Common methods:
- `.len()`, `.push(x)` and `.pop()` (on `var` bindings) are the base methods
- With `use std/list`: `.is_empty()`, `.contains(x)`, `.join(sep)` (on `List<String>`), `.sum()`
- A list is changed with `for`, not with a method: `for x in items { x * 2 }` is the list of the body values and `continue` leaves an element out.
- Higher-order, also from `std/list`: `.find(fn(x) { ... })`, `.any(fn(x) { ... })`, `.all(fn(x) { ... })`, `.fold(init, fn(acc, x) { ... })`, `.sort_by(fn(a, b) { ... })`, `.sort_by_key(fn(x) { ... })`, `.group_by(fn(x) { ... })`
- The function given to `.sort_by` returns an `Int`: negative when `a` comes first, positive when `b` comes first, `0` to keep their order (`fn(a, b) { a.price - b.price }`). To sort by one value, `.sort_by_key(fn(x) { x.name })` is shorter.

### `Map<K, V>`

```rust
# fn main() {
let headers = { "content-type": "application/json" }
let ct: String? = headers["content-type"]

var counts: Map<String, Int> = {}
counts["apples"] = 3
counts["pears"] = 5
# println("${ct} ${counts}")
# }
```

Base methods: `.len()` and `.remove(k)`. With `use std/map`: `.is_empty()`, `.contains_key(k)`, `.keys()`, `.values()`. Reading is the index, `counts[k]`, which returns a `V?`; there is no `.get(k)`. Writing is the index assignment, `counts[k] = v`, on a `var`; there is no `.insert(k, v)`.

Walk a map with `for (key, value) in counts { ... }`: every key with its value, in insertion order (`for (key, _) in counts` when only the keys are needed; `counts.keys()` and `counts.values()` are lists, for a place that needs one). Lists and maps have no `.iter()` and no `.collect()`.

Two maps are equal when they hold the same keys with equal values, whatever order they were built in: `{"a": 1, "b": 2} == {"b": 2, "a": 1}` is `true`. The same holds for a map inside a list, a struct or an enum, and for a map used as a key. A walk over a map still follows insertion order. Lists are equal only item by item in the same order.

---

## `let` vs `var` and Copy-on-Write (CoW) Value Semantics

RustScript has **no `&` references, no borrow checker, and no aliased mutable state**:

- `let` creates an **immutable** binding.
- `var` creates a **mutable** binding.
- Assigning or passing a `struct`, `List`, or `Map` behaves as an independent **value** (backed by reference-counted Copy-on-Write buffers in the VM so copies are O(1) until mutated).

```rust
# fn main() {
let a = [1, 2, 3]
var b = a        // O(1) CoW share
b.push(4)        // Copies only on mutation; `a` is still [1, 2, 3]
assert_eq(a.len(), 3)
assert_eq(b.len(), 4)
# }
```

> **Coming from Rust?** Remember:
> - Use `var x = ...`, **not** `let mut x = ...`.
> - No `&` or `&mut` in signatures—just pass values (or `mut self` on methods).
> - Use `[]` and `{}`, **not** `Vec::new()` or `HashMap::new()`.
> - Rust type names are not types: write `List<T>`, `Map<K, V>`, `T?`, `Int`, `Float`, `Bool`, `String` for `Vec<T>`, `HashMap<K, V>`, `Option<T>`, `i64`, `f64`, `bool`, `&str`. The compiler names the RustScript type in the error.
> - Use `assert_eq(a, b)` (regular function), **not** `assert_eq!(a, b)`.
