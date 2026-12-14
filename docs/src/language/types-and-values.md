# Types, Values & Copy-on-Write

RustScript is **statically typed** with local type inference, **no implicit coercions**, and **no `null` or `undefined`**. A statement ends with its line: a `;` is an error, at the end of a line or between two statements, and so are two statements on one line.

## Built-in Primitives

| Type | Literals & Constructors | Notes |
| :--- | :--- | :--- |
| `Int` | `42`, `-7`, `Int.parse("42") -> Int?`, `Int.from_decimal(d)`, `Int.from_float(f)` | 64-bit signed integer; both conversions cut off the fraction; `+ - *` stop on overflow, `a.wrapping_add(b)`, `wrapping_sub`, `wrapping_mul` wrap around; bit operators `&` `\|` `^` `<<` `>>` `!` (see [Operators](#operators)) |
| `Float` | `3.14`, `0.0`, `Float.parse(s) -> Float?`, `Float.from_int(n)`, `Float.from_decimal(d)` | 64-bit IEEE-754 float; `f.round()` is the nearest `Int` (halves away from zero), `f.floor()` the next `Int` down, `f.ceil()` the next `Int` up; a value that does not fit an `Int` is a runtime error |
| `Decimal` | `19.99d`, `0d`, `Decimal.from_int(n)`, `Decimal.parse(s) -> Decimal?` | Exact base-10 arithmetic (never drifts on money/billing); division truncates to 6 fractional digits (`10d / 3d == 3.333333d`); `d.round(2)` rounds half away from zero **and keeps 2 fractional digits** (`19.9d.round(2)` is `19.90`); `d.floor()` is the next `Int` down and `d.ceil()` the next `Int` up (a value that does not fit an `Int` is a runtime error) |
| `BigInt` | `BigInt.parse(s) -> BigInt?`, `BigInt.parse(s, 16)`, `BigInt.from_int(n)` | A whole number of any size; `+ - * / %` never overflow and cut toward zero as for `Int`; no literal and no mixing with `Int` (`BigInt.from_int(n)` converts); JSON a string of its digits; `pow`, `to_base` and `to_int() -> Int?` after `use std/math` |
| `Bool` | `true`, `false` | Logical `&&`, `||`, `!` |
| `String` | `"hello ${name}"`, `"""..."""` | UTF-8 strings; `"""` strips common leading indentation automatically |
| `Bytes` | `Bytes.from_utf8(s)`, `bytes.to_utf8()`, `bytes.to_base64()`, `Bytes.from_hex(s)` | Raw binary buffers (files, multipart uploads, crypto); written as base64, base32 or hex text and read back with `Bytes.from_*` |
| `DateTime` | `DateTime.parse("2026-11-28T12:00:00Z") -> DateTime?`, `DateTime.from_unix(sec)` | A UTC instant to the nanosecond; `parse` reads RFC 3339, `Z` or an offset like `+02:00` (converted to UTC, so `2026-01-02T03:04:05+02:00` is `2026-01-02T01:04:05Z`), or any shape with a layout (see [Times](#times)) |
| `Date` | `Date.parse("2026-11-28") -> Date?`, `Date.from_parts(2026, 11, 28) -> Date?` | A day of the calendar, without a time of day or a zone |
| `Duration` | `Duration.hours(1)`, `Duration.minutes(n)`, `Duration.seconds(n)`, `Duration.ms(n)`, `Duration.micros(n)`, `Duration.nanos(n)`, `Duration.parse("1h30m") -> Duration?` | A signed span of time to the nanosecond (up to about 292 years); prints as `1h30m0s` |
| `Zone` | `Zone.named("Europe/Berlin") -> Zone?`, `Zone.utc()` | An IANA time zone from the database built into `rsc`, the same on every machine |
| `Html` | `<div>"Hello"</div>` | XSS-safe HTML value (auto-escapes interpolated strings) |
| `Json` | `json::parse(raw)` | Dynamic JSON escape hatch |
| `()` | `()` | "No value": `-> Result<(), Error>`. A function that returns nothing needs no `->`. There is no `Unit` or `void` name |

`Int.parse`, `Float.parse` and `Decimal.parse` read plain numbers only: an optional `-`, digits and (not for `Int`) an optional `.digits`. Spaces, `+`, `_`, a `d` suffix, `"1."`, `".5"`, exponents, `"inf"` and `"NaN"` give `None`; call `.trim()` first when the text may carry spaces. `Int.parse(text, base)` reads the same form in a base from 2 to 36 (`Int.parse("ff", 16)`), and `n.to_base(16)` writes it; `Bool.parse(text)` reads `"true"` or `"false"`.

Numbers never convert silently and there is no `as` cast: every conversion is `Target.from_source(value)` as listed above, except `b.to_int()` of a `BigInt`, which returns an `Int?` because most `BigInt`s do not fit. A `Float` becomes a `Decimal` through its text, `Decimal.parse("${f}")`, which returns a `Decimal?`. `amount.round(2)` is the one way to a money amount with two decimals; `places` goes from 0 to 18.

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

`a.min(b)` and `a.max(b)` give the smaller and the greater of two values of the same type that `<` orders (`Int`, `Float`, `Decimal`, `BigInt`, `Duration`, `String`, `Date`, `DateTime`), and `a.compare(b)` gives `-1`, `0` or `1` as `a` is smaller, equal or greater, the comparator `sort_by` takes (a `NaN` counts as greater than every number, as when sorting). `n.abs()`, `f.abs()` and `d.abs()` give a number without its sign and keep its type; `abs` of the smallest `Int`, or of the one `Decimal` that cannot be negated, is a runtime error. A minus binds looser than a method call, so `-5.abs()` would be `-(5.abs())`: it is an error that asks for `(-5).abs()` or `-(5.abs())`.

The base `String` has one method, `.len()` (characters). With `use std/text` a file also has methods to search (`.contains(s)`, `.index_of(s)`, `.count(s)`), cut (`.slice(start, end)`, `.split(sep)`, `.split_once(sep)`, `.words()`), trim, pad, change case, classify (`.is_digit()`, `.is_letter()`, …), quote and go through `.chars()`; see [Lists, Maps & Texts](../standard-leafs/lists-maps-and-texts.md).

- `text.chars()` is a `List<String>` with one one-character `String` per character (`"héllo".chars().len() == 5`). It is the one way through the characters: `for c in text.chars() { ... }`. `for c in text` is a compile error.
- `text.split(sep)` needs a non-empty separator; `split("")` is an error that points to `.chars()`.
- A part of a string is `text.slice(start, end)`: positions count characters, and an `end` past the end of the text stops there.

## Operators

From the tightest to the loosest: prefix `-` and `!`; `*` `/` `%`; `+` `-`; `<<` `>>`; `&`; `^`; `|` (so far as in Rust); the range `start..end`; `<` `<=` `>` `>=`; `==` `!=`; `&&`; `||`; `??`. So `flags & mask != 0` is `(flags & mask) != 0` and `1 + 2 << 3` is `24`.

The bit operators work on the 64-bit two's complement pattern of an `Int` and on nothing else: `a & b`, `a | b`, `a ^ b` (exclusive or; a power is `x.pow(y)` of `std/math`), `n << k` (zeros come in), `n >> k` (the sign bit comes in), and `!n` flips every bit (on a `Bool`, `!` stays the logical not). A count of 64 or more leaves only the incoming bits; a negative count is a compile error when it is a literal and stops the program otherwise. `x &= m`, `x |= m`, `x ^= m`, `x <<= k` and `x >>= k` assign the result back. `std/math` adds what has no operator, such as `n.shift_right_unsigned(k)` and `n.count_ones()`.

`+`, `-` and `*` on an `Int` stop the program when the result does not fit. `a.wrapping_add(b)`, `a.wrapping_sub(b)` and `a.wrapping_mul(b)` wrap around on the 64 bits instead, for hashes and checksums:

```rust
fn fnv_1a(text: String) -> Int {
    let data = Bytes.from_utf8(text)
    var hash = -3750763034362895579
    for i in 0..data.len() {
        hash ^= data.read_uint(i, 1) ?? 0
        hash = hash.wrapping_mul(1099511628211)
    }
    hash
}
```

## Times

A `DateTime` is an instant, the same everywhere; a `Date` is a day of the calendar; a `Duration` is the time between two instants. The operators work where they mean one thing: `moment + duration` and `moment - duration` are a `DateTime`, `later - earlier` is a `Duration`, durations add and subtract and take `* n` and `/ n` with an `Int`, and `<` orders each of the three types. Anything else, such as `date - date` or `duration + moment`, is a compile error whose help names the way.

```rust
# fn main() {
let start = DateTime.parse("2026-03-28T09:00:00Z") ?? DateTime.from_unix(0)
let lunch = start + Duration.hours(3) + Duration.minutes(30)
let worked = lunch - start
println("${worked} ${worked.minutes()} ${worked * 2}")
println("${Duration.parse("1.5h")} ${Duration.ms(1500)} ${-worked}")
# }
```

prints `3h30m0s 210 7h0m0s`, then `Some(1h30m0s) 1.5s -3h30m0s`. A duration in whole units (`hours()`, `minutes()`, `seconds()`, `ms()`, `micros()`, `nanos()`) is cut toward zero; `d.truncate(unit)` and `d.round(unit)` (halves away from zero) keep a `Duration`, and `d.abs()` drops its sign. `Duration.parse` reads what a `Duration` prints: numbers with a unit (`h`, `m`, `s`, `ms`, `us` or `µs`, `ns`), fractions allowed, one sign in front, and a bare `0`.

**Calendar parts** belong to a `Date`: `year()`, `month()` (1 to 12), `day()`, `weekday()` (Monday 1 to Sunday 7, as ISO 8601 counts), `year_day()` (1 to 366) and `iso_week()`, the ISO week-numbering year with the week, `(2025, 1)` for 2024-12-30. A `DateTime` gives its day with `moment.date(zone)` and its time of day with `hour(zone)`, `minute(zone)`, `second(zone)` and `nanosecond()`. Every `zone` parameter may be left out and is then UTC.

**Calendar arithmetic**: `add_years(n)`, `add_months(n)` and `add_days(n)` on a `Date`, and the same on a `DateTime` with a zone as the second argument, which keeps the wall clock time of that zone across a change to or from summer time (`moment + Duration.hours(24)` does not). A day the target month lacks carries over into the next month: January 31 plus one month is March 3 (March 2 in a leap year), February 29 plus one year is March 1. `a.days_until(b)` counts the days from one date to another. `moment.truncate(unit)` and `moment.round(unit)` (halves up) count whole units from 0001-01-01, a Monday, so a week of `Duration.hours(24) * 7` starts on a Monday; the start of a day in a zone is `moment.date(zone).at(0, 0, 0, zone)`.

**Zones**: `day.at(hour, minute, second, zone)` is the instant at which the wall clock of the zone shows that time. A time the clock skips when summer time starts (02:30 on 2026-03-29 in `Europe/Berlin`) is read with the offset before the change, so it moves forward by the gap (03:30 CEST); a time the clock shows twice when summer time ends is the earlier of the two. `zone.offset(moment)` is how far the zone is ahead of UTC at that instant, and `"${zone}"` is its IANA name. The zone a machine is set to is an effect and comes from `Clock.local_zone()`.

**Layouts** say how a time is written. `moment.format(layout, zone)` writes one, `DateTime.parse(text, layout, zone)` and `Date.parse(text, layout)` read one and give `None` when the text does not fit or names a day that does not exist. A text without an offset is wall clock time of the zone (UTC when left out).

| Specifier | Meaning | Specifier | Meaning |
| :--- | :--- | :--- | :--- |
| `%Y` | year, `2026` | `%y` | year in two digits, `26` (read: 69-99 are 19xx) |
| `%m` | month, `01`-`12` | `%d` | day, `01`-`31` |
| `%H` | hour, `00`-`23` | `%I` `%p` | hour `01`-`12` with `AM`/`PM` |
| `%M` | minute | `%S` | second; reading also takes a fraction such as `05.25` |
| `%3f` `%6f` `%9f` | milliseconds, microseconds, nanoseconds of the second | `%j` | day of the year, `001`-`366` |
| `%a` `%A` | `Mon`, `Monday` | `%b` `%B` | `Jan`, `January` |
| `%u` | weekday, 1 (Monday) to 7 | `%V` `%G` | ISO week and its year |
| `%z` `%:z` | offset `+0100`, `+01:00` (reading also takes `Z`) | `%Z` | abbreviation, `CET` |
| `%%` | a `%` | | |

`%j`, `%u`, `%V`, `%G` and `%Z` are written only: they repeat what the date says or name more than one zone (`CST`), so a layout with them cannot be read. An unknown specifier in a layout written as a literal is a compile error; in a layout built while the program runs it is a runtime error. The common layouts:

| Shape | Writing | Reading |
| :--- | :--- | :--- |
| RFC 3339 / ISO 8601 | `moment.to_iso()` (`2026-11-28T12:00:00Z`, a fraction of a second only when there is one) | `DateTime.parse(text)` |
| RFC 1123, the HTTP date | `moment.format("%a, %d %b %Y %H:%M:%S GMT")` | `DateTime.parse(text, "%a, %d %b %Y %H:%M:%S GMT")` |
| Date only | `"${day}"` (`2026-11-28`) | `Date.parse(text)` |
| Time only | `moment.format("%H:%M:%S", zone)` | `DateTime.parse(text, "%H:%M:%S")` (on 1970-01-01) |

```rust
# fn main() {
let berlin = Zone.named("Europe/Berlin") ?? Zone.utc()
let meeting = DateTime.parse("28.03.2026 09:30", "%d.%m.%Y %H:%M", berlin) ?? DateTime.from_unix(0)
let next_week = meeting.add_days(7, berlin)
println(next_week.format("%A %d %B %Y, %H:%M %Z", berlin))
let due = (Date.parse("2026-01-31") ?? meeting.date()).add_months(1)
println("${due} ${due.weekday()} ${due.iso_week()}")
# }
```

prints `Saturday 04 April 2026, 09:30 CEST` (summer time started in between, the wall clock time stays) and `2026-03-03 2 (2026, 10)`.

A `Date`, `Duration` and `Zone` become text by interpolation, `"${day}"`, `"${span}"`, `"${zone}"`; they are text in JSON: `"2026-11-28"`, `"1h30m0s"`, `"Europe/Berlin"`. In SQL a `Date` is `TEXT` (`YYYY-MM-DD`, which sorts by day), a `Zone` is `TEXT`, and a `Duration` is an `INTEGER` of nanoseconds, so `SUM` and `ORDER BY` work on it. A `DateTime` is ISO text in both, with a fraction of a second only when it has one (in SQL always nine digits of it, so that times sort); a JSON number or an SQL `INTEGER` read as a `DateTime` is seconds since 1970. `rsc types` writes all four as `string`.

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
- With `use std/list`: `.is_empty()`, `.contains(x)`, `.index_of(x)`, `.join(sep)` (on `List<String>`), `.sum()`, `.min()`, `.max()`, `.reverse()`, `.slice(start, end)`, `.chunk(size)`, `.dedupe()`, `.is_sorted()`, `.binary_search(x)`, `.heap_push(x, key)`, `.heap_pop(key)`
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
