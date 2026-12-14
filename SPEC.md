# RustScript v0.3 Language Specification & Tour

This document defines the concrete v0.3 syntax, type system, capability model, and standard workflows for **RustScript** (`.rsx`).

> [!IMPORTANT]
> **Design Rule:** Each thing is written one way, so a person or an agent writing RustScript never has to choose between two spellings, and the grammar stays small enough to fit in a single LLM prompt. The rule limits how the base language spells things, not what the standard modules can do: the standard modules aim to cover what the Go standard library covers, whether or not an application needs a piece yet. v0.3 introduces closure capability inference, `concurrent` parallel calls (each on its own OS thread), streaming SSE & multipart HTTP helpers, standalone `rsc build`, `rsc fmt` formatting, and IDE symbol/hover/definition support.

> **The complete list.** Every keyword, form, operator, built-in type, method and function of the core language is on one page, [The Language Surface](docs/src/language/surface.md), with what each is for. That page is generated from a list that is checked against the compiler in both directions.

> **One spelling.** Where `rsc fmt` writes one form, the compiler reads only that form. Each of these is one error whose help shows what to write, and `rsc fmt` rewrites all of them:
> - a `;` at the end of a line or between two statements, and two statements on one line without a `;` (one statement per line)
> - `use std/http::Response` for `use std/http::{Response}`, and `!Sql, Http` for `!Sql, !Http`
> - struct fields, enum variants and `match` arms that are not separated by commas, and a `,` directly before `)`, `]` or `}` on the same line
> - `pub` on a method of an interface, of a capability or of an `impl` of an interface, `capability Store` without `{}`, a type in parentheses (`(Int)`), a function type without its result (`fn(Int)` for `fn(Int) -> ()`), type arguments on the type of an `impl` (`impl<T> Box<T>` for `impl<T> Box`)
> - parentheses around the condition of `if` or the list of `for`, `value.method::<T>()`, a spread behind a field (`Point { x: 1, ...base }`), a field without its value (`Point { x }`), `[first, ...]` in a pattern
> - `1_000`, `007`, `1.50` (a `Decimal` keeps its digits: `1.50d`), `"\$5"`
> - `<br></br>` for `<br />`, `class=${"x"}` for `class="x"`, `${"text"}` for `"text"` as a child, `disabled=${true}` for `disabled` and `disabled=${false}` for leaving it out
> - `-> ()` on a function that returns nothing, `Open()` for `Open` (a variant without data), `return total` as the last line of a function (and `return` or `()` as the last line of a function without a result), a `,` behind a `match` arm that is a block, a list, map or argument list broken over several lines without a `,` after its last element, a `mock` whose body is only another `mock`, `else {}`, `!Store` on a method of `capability Store`, `Shape::Rect { x, .. }` and `Shape::Rect { x: x }` in a pattern for `Shape::Rect { x }`
>
> The type checker rejects the same way, as an error, what only types can tell: a struct built like a call (`Point(1, 2)` for `Point { x: 1, y: 2 }`), a variant in a pattern without its enum (`Open =>` for `Status::Open =>`), `println(count)` for `println("${count}")` (`println` and `print` take one `String`), `.clone()`, `+` on two texts for `"${a}${b}"` and `s += "b"` for `s = "${s}b"`, a list method that does not exist (`items.map(...)`, `items.filter(...)`: a list is changed with `for`), and a `main` with a result (it prints with `println` and returns nothing, or a `Result<(), E>`).
>
> **Warnings.** Advice about a program that is valid is a warning of the phase `lint`: the program still checks and runs, `rsc check`, `run`, `test`, `dev` and `build` print the warnings (with `"severity":"warning"` in `rsc check --json`), and `rsc fix` applies their fixes. They are `done == false` for `!done`, a binding that is never read (`Some(unused)` for `Some(_)`), a `var` that is never changed, an effect in a signature that the body never uses, `Decimal.from_int(1)` for `1d`, a closure that only calls a function with its own parameters (`items.sort_by_key(fn(x) { double(x) })` for `items.sort_by_key(double)`), a `match` on a `Bool` for `if`, a variable rebuilt from itself (`point = Point { ...point, x: 2 }` for `point.x = 2`), and a function named `map` or `filter` that takes a list and a function, defined or called (a package may offer it, `for x in items { ... }` is the usual way to change a list); also a statement whose value is dropped and has no effect (`1 + 2`, a bare name, a call of a function that does nothing) with the help "bind it with `let` or remove it". `concurrent` with fewer than two calls is the error "`concurrent` runs two or more calls" (help: call it directly).

---

## 1. Built-in Types (Applications-First)

JavaScript and TypeScript force application code through three constant traps:
1. **IEEE-754 `number` for everything** (`0.1 + 0.2 === 0.30000000000000004` in billing code).
2. **Two empty values** (`null` vs `undefined`) plus truthy/falsy coercion (`"" == 0`).
3. **Stringly-typed dates and raw HTML concatenation** (timezone bugs and XSS vulnerabilities).

RustScript makes application primitives first-class citizens from day one:

### Primitive Types

| Type | Representation & Guarantees | Example Literal / Construction |
| :--- | :--- | :--- |
| `Int` | 64-bit signed integer (`i64`), checked overflow (also in `abs` of the smallest `Int`); `wrapping_add`, `wrapping_sub`, `wrapping_mul` wrap; bit operators `&` `\|` `^` `<<` `>>` `!` | `42`, `1000000` |
| `Float` | 64-bit IEEE-754 float (`f64`) for scientific/layout math | `3.14159` |
| `Decimal` | Exact 128-bit base-10 fixed-point for money (`0.10d + 0.20d == 0.30d`) | `19.99d`, `Decimal.parse("19.99")` |
| `BigInt` | A signed whole number of any size, for numbers beyond the 64 bits of an `Int` (keys, hashes, exact counting); `+ - * / %` never overflow and cut toward zero as for an `Int`, `/` and `%` by zero are the runtime errors `division by zero` and `remainder by zero`, `==`, `<` and the `Ordered` bound; interpolation writes the decimal digits and JSON a string of them (`"123"`; a JSON number is read when it fits 64 bits); `pow`, `to_base`, `to_int` after `use std/math`; no literal and no mixing with `Int` (`b + 1` is an error whose help is `BigInt.from_int(1)`); `Sql` stores it as TEXT | `BigInt.parse("123456789012345678901234567890") -> BigInt?`, `BigInt.parse("ff", 16)`, `BigInt.from_int(n)` |
| `Bool` | Strict boolean (`true` / `false` — zero truthy/falsy coercion) | `true`, `false` |
| `String` | Single immutable UTF-8 string type (no `String` vs `&str` split) | `"Hello, ${name}!"` |
| `Bytes` | Immutable byte buffer for files, hashes, and binary payloads; `to_base64`, `to_base64_url`, `to_base32`, `to_base32_hex` (each `padded = true`), `to_hex` and `to_quoted_printable` write it as text, `Bytes.from_base64(text) -> Bytes?` and the matching `from_*` read it back; `Bytes.from_int(n, size, little_endian = false)`, `data.read_int`/`read_uint(offset, size, little_endian = false) -> Int?`, `Bytes.from_varint`/`from_uvarint(n)` and `data.read_varint`/`read_uvarint(offset) -> (Int, Int)?` hold numbers as fixed-width bytes or varints; `a + b` joins two, and `slice(start, end = len)`, `index_of`/`last_index_of(part) -> Int?`, `contains`, `starts_with`, `ends_with` and `split(separator) -> List<Bytes>` find and cut them, every position counting bytes | `Bytes.from_utf8("abc")` |
| `DateTime` | Immutable UTC instant to the nanosecond with native ISO-8601 JSON codec | `DateTime.parse("2026-11-28T12:00:00Z")`; an offset such as `+02:00` is accepted and converted to UTC; `DateTime.parse(text, layout, zone)` reads other shapes; `moment + duration`, `later - earlier` is a `Duration`; `moment.hour(zone)`, `moment.date(zone)`, `moment.add_months(n, zone)`, `moment.format(layout, zone)`, `truncate`/`round` |
| `Date` | A calendar day without time or zone; JSON `"2026-11-28"`, SQL `TEXT` | `Date.parse("2026-11-28")`, `Date.from_parts(y, m, d) -> Date?`; `year()`, `month()`, `day()`, `weekday()` (Monday 1), `year_day()`, `iso_week()`, `add_years`/`add_months`/`add_days` (a day the month lacks carries over: Jan 31 + 1 month is Mar 3 or 2), `days_until`, `at(h, m, s, zone)`, `format(layout)`; text by interpolation, `"${day}"` |
| `Duration` | A signed span to the nanosecond; JSON `"1h30m0s"`, SQL `INTEGER` nanoseconds | `Duration.hours(n)` … `Duration.nanos(n)`, `Duration.parse("1h30m")`; `+`, `-`, `* n`, `/ n`, `<`; `hours()` … `nanos()` cut toward zero, `abs`, `truncate`, `round` |
| `Zone` | An IANA time zone from the database built into the toolchain | `Zone.named("Europe/Berlin") -> Zone?`, `Zone.utc()`; a time the clock skips moves forward by the gap, a time shown twice is the earlier; layouts use `%Y %m %d %H %M %S %3f %z %Z …` |
| `Html` | Structured, auto-escaped HTML fragment (XSS-safe by construction) | `<p class="lead">${title}</p>` |
| `Json` | Explicit dynamic JSON value (`Null`, `Bool`, `Number`, `Str`, `Arr`, `Obj`); a type of `std/json`, imported with `use std/json::{Json}` | `json::parse(raw_payload)?` |

`Decimal` addition, subtraction and multiplication are exact. Division keeps six fractional digits and truncates the rest toward zero, it does not round: `10d / 3d` is `3.333333`, `2d / 3d` is `0.666666`, `-2d / 3d` is `-0.666666`, `1d / 3000000d` is `0`. Trailing zeros are dropped, but never below the larger scale of the two operands (`1.10d / 1d` is `1.10`). `%` is the exact remainder of a division, with the sign of the left operand (`7.5d % 2d` is `1.5`, `-7.5d % 2d` is `-1.5`); `% 0d` is the runtime error `division by zero`. Division by zero is a runtime error. So is a result that does not fit: the digits of a `Decimal` without the point are a 128-bit integer, at most `170141183460469231731687303715884105727` (39 digits, so every 38-digit number fits and some 39-digit ones do), and it has at most 255 fractional digits. A literal that needs more is a compile error that names the limit, and an operation that would need more stops the program with `Decimal overflow in ...` instead of returning a wrong number. Comparisons never overflow.

`n.abs()`, `f.abs()` and `d.abs()` give the number without its sign, in its own type; `abs` of the smallest `Int` or of the one `Decimal` that cannot be negated is a runtime error. A minus binds looser than a method call or a field access, so `-5.abs()` is `-(5.abs())` and a minus directly in front of one on a number or path is the error "a minus in front of a method call applies to the result of the call" (help: `(-5).abs()` or `-(5.abs())`). Interpolating a tuple, list, map, struct, enum or optional prints RustScript literal syntax (`(1, "a")`, `[1, 2]`, `{"a": 1}`, `Point { x: 1 }`, `Shape::Circle(1.5)`, `Some(1)`), texts inside quoted and escaped. A string has the escapes `\n`, `\r`, `\t`, `\"`, `\\`, `\u{e9}` (1 to 6 hex digits of a Unicode scalar value; `\u{D800}` or `\u{110000}` is an error) and `\${` for a literal `${`.

Every type `<` orders (`Int`, `Float`, `Decimal`, `BigInt`, `Duration`, `String`, `Date`, `DateTime`) has `a.min(b)`, `a.max(b)` and `a.compare(b)`, the argument of the same type. `compare` is `-1`, `0` or `1` as `a` is smaller, equal or greater, the comparator `sort_by` takes (`people.sort_by(fn(x, y) { x.name.compare(y.name) })`); a `NaN` counts as greater than every number, as when sorting, and texts order by code points.

### Operators and Precedence

From the tightest to the loosest; the arithmetic and bit operators bind as in Rust:

| Level | Operators | On |
| :--- | :--- | :--- |
| prefix | `-x`, `!x` | `-` on numbers and `Duration`; `!` negates a `Bool` and flips every bit of an `Int` |
| multiplicative | `*` `/` `%` | numbers; `Duration * Int`, `Duration / Int` |
| additive | `+` `-` | numbers, `List + List`, `DateTime ± Duration`, `Duration ± Duration`, `DateTime - DateTime` |
| shift | `<<` `>>` | `Int` |
| bit and | `&` | `Int` |
| exclusive or | `^` | `Int` |
| bit or | `\|` | `Int` |
| range | `start..end` | `Int` |
| order | `<` `<=` `>` `>=` | the ordered types |
| equality | `==` `!=` | every comparable type |
| logical and | `&&` | `Bool`, short-circuit |
| logical or | `\|\|` | `Bool`, short-circuit |
| fallback | `??` | `T?` on the left, right-associative |

So `flags & mask != 0` is `(flags & mask) != 0`, `1 + 2 << 3` is `24`, and `0..1 << k` is `0..(1 << k)`. Every operator with two operands besides `??` groups from the left. `+=`, `-=`, `*=`, `/=`, `&=`, `|=`, `^=`, `<<=` and `>>=` assign the result back.

**The bit operators** `&` (and), `|` (or), `^` (exclusive or), `<<`, `>>` and prefix `!` work on the 64-bit two's complement pattern of an `Int` (`-1` has all 64 bits set) and on nothing else: `true & false` is the error "`&` works on the bits of an `Int`, found `Bool`" (help: `a && b`), and `2.0 ^ 3.0` says that `^` is not a power (help: `x.pow(y)` after `use std/math`). They never overflow. `n << k` lets zeros in from the right and `n >> k` is arithmetic, the sign bit comes in from the left, as for Rust's `i64`; a count of 64 or more leaves only those (`1 << 64` is `0`, `-1 >> 64` is `-1`). A negative count is a compile error when it is a literal ("`<<` moves the bits by zero places or more, found -1", help: shift the other way), an error at a `const` whose value needs one, and stops the program otherwise. The shift that lets zeros in from the left is `n.shift_right_unsigned(k)` of `std/math`, which also has `rotate_left`, `count_ones` and the other bit methods that have no operator. They exist because hashes, checksums, flags and binary formats are a chain of bit operations, and the method spelling they replace (`h.bit_xor(b).shift_left(5)`) hid the arithmetic of such code and differed from the Rust or C it is often ported from. A prefix `&x` stays the borrow error and `|x| ...` the closure error; `>>` is two `>` written together, so `List<List<Int>>` still closes two lists.

**Wrapping arithmetic.** `+`, `-` and `*` on an `Int` stop the program when the result does not fit, with the runtime error ``Int overflow in `+` ``. A hash or a checksum that wants the result on the 64 bits says so with `a.wrapping_add(b)`, `a.wrapping_sub(b)` and `a.wrapping_mul(b)`, base methods without an import: `9223372036854775807.wrapping_add(1)` is the smallest `Int`.

### Converting Between Number Types, and Rounding

Numbers never convert silently, and there is one way per direction: a function of the target type, `Target.from_source(value)`. Text is read with `Target.parse(text)`.

| From → To | Write | Behaviour |
| :--- | :--- | :--- |
| `Int` → `Decimal` | `Decimal.from_int(n)` | Exact. |
| `Int` → `Float` | `Float.from_int(n)` | The nearest `Float` (exact up to 2^53). |
| `Int` → `BigInt` | `BigInt.from_int(n)` | Exact. |
| `BigInt` → `Int` | `b.to_int()` (`use std/math`) | An `Int?`: `None` when the number does not fit into 64 bits, so the check cannot be forgotten. |
| `Decimal` → `Int` | `Int.from_decimal(d)` | Cuts off the fraction, toward zero: `19.99d` is `19`, `-19.99d` is `-19`. A value outside the `Int` range is a runtime error. |
| `Float` → `Int` | `Int.from_float(f)` | Cuts off the fraction, toward zero. `NaN`, an infinity or a value outside the `Int` range is a runtime error. |
| `Float` → `Int`, rounded | `f.round()`, `f.floor()`, `f.ceil()` | The nearest `Int` (halves away from zero), the next `Int` down, the next `Int` up: `2.5.round()` is `3`, `(-2.5).floor()` is `-3`, `2.1.ceil()` is `3`. The same runtime error when the result does not fit. |
| `Decimal` → `Float` | `Float.from_decimal(d)` | The nearest `Float`. |
| `Float` → `Decimal` | none | Not every `Float` is a decimal number. Go through its text: `Decimal.parse("${f}")` returns a `Decimal?`. |
| `String` → number | `Int.parse(s)`, `Float.parse(s)`, `Decimal.parse(s)`, `BigInt.parse(s)` | Return `Int?`, `Float?`, `Decimal?`, `BigInt?`: `None` when the text is not a number. |

`Int.parse`, `Float.parse` and `Decimal.parse` read one form only: an optional leading `-`, one or more digits and, for `Float` and `Decimal`, optionally a `.` followed by one or more digits (`"7"`, `"-7"`, `"007"`, `"19.99"`, `"-0.5"`). Everything else is `None`: spaces around the number (`" 7"`; call `.trim()` first), a `+` sign, `_` separators, a `d` suffix, a missing side of the dot (`"1."`, `".5"`), an exponent (`"1e3"`), `"inf"` and `"NaN"`, a fraction for `Int.parse` (`"7.0"`), and a number that does not fit (an `Int` beyond 64 bits, a `Decimal` with more than 38 fractional digits or beyond 128 bits).

`Int.parse(text, base)` reads a whole number in a base from 2 to 36 (default 10) in the same one form, its digits `0`–`9` and then letters in either case (`Int.parse("ff", 16)` and `Int.parse("FF", 16)` are `Some(255)`), and `n.to_base(base)` writes it back with lower-case letters and a `-` for a negative number (`255.to_base(16)` is `"ff"`, `(-5).to_base(2)` is `"-101"`); `Int.parse(n.to_base(b), b)` is `Some(n)` for every `Int`. There is no `0x` prefix: the base is the argument. A base outside 2 to 36 is an error, at compile time for a literal and at run time otherwise. `Bool.parse(text)` reads `"true"` and `"false"`, nothing else, as a `Bool?`.

`d.round(places)` rounds a `Decimal` half away from zero to `places` fractional digits, and the result **has exactly that many**: `19.9d.round(2)` is `19.90`, `2.345d.round(2)` is `2.35`, `-2.345d.round(2)` is `-2.35`, `7d.round(2)` is `7.00`. This is the one way to get a money amount with two decimals, in text (`"${total.round(2)}"`) and in JSON alike. `places` is an `Int` from 0 to 18; anything else is an error (at compile time for a literal, at run time otherwise). The nearest `Int` is `Int.from_decimal(d.round(0))`. `d.floor()` and `d.ceil()` are the next `Int` down and up, as for a `Float`: `2.5d.floor()` is `2`, `(0d - 2.5d).floor()` is `-3`, `2.1d.ceil()` is `3`, and a result that does not fit into an `Int` is a runtime error.

`BigInt.parse(text, base = 10)` reads the same one form as `Int.parse(text, base)`, of any length, and `b.to_base(base)` writes it back as `n.to_base(base)` does (`BigInt.parse("-ff", 16)` is `Some(-255)`, `BigInt.from_int(2).pow(100).to_base(16)` is `"1"` and 25 zeros). `b.pow(exponent)` takes an exponent of 0 or more (a negative one is an error, at compile time for a constant) and stops the program with `BigInt overflow in pow` when the result would need more than 67108864 bits.

There is no `as` cast and no `.to_int()`, `.to_float()` or `.to_decimal()` (the one exception is `b.to_int()` of a `BigInt`, which returns an `Int?`), and a `Decimal` has no `.to_fixed(n)`: each is a compile error whose help names the form above.

A `Float` is put into text with a given number of fractional digits by `f.to_fixed(places)` and in exponent form by `f.to_exponential(places)`, `places` from 0 to 100 (checked like `round`'s): `2.5.to_fixed(2)` is `"2.50"`, `12345.678.to_exponential(2)` is `"1.23e4"`. Both round the exact binary value of the `Float` half to even, so `2.675.to_fixed(2)` is `"2.67"` (2.675 is stored as 2.67499…) and `0.125.to_fixed(2)` is `"0.12"`; `NaN`, `inf` and `-inf` are written as interpolation writes them. They give text, not a number: an amount that stays a number with two decimals is a `Decimal` and `d.round(2)`. `Float.parse` does not read the exponent form; `json::decode<Float>(text)` does.

### Collections & Optionals

- **`List<T>`** — Dynamic, value-semantic array: `[1, 2, 3]`.
  - Reading never panics: `items[0]` returns `T?` (`Some(1)` or `None`). Writing is different: `items[5] = 3` on a list shorter than that is a runtime error (`index 5 is out of bounds for a list of length 2`), and writing to a map key adds it.
  - **Changing an element in place:** on a `var` (or `mut self`) the places `cs[0].n = 5`, `cs[0].n += 1`, `m["a"][0] = 3`, `grid[1][2] = 7`, `p.items[0] = x` are assignable, and a `mut self` method (or `push`, `pop`, `remove`) is called on one: `cs[0].inc()`. Called on a value that is no place, as in `mk().inc()`, it is the error "`inc` is a `mut self` method, so it needs a `var` or a field or element of one" (help: keep the value in a `var` first: `var value = mk()`, then `value.inc()`). Reading `cs[0]` as a value stays `C?`. A missing index or key on the way to the last step is a runtime error (`index 5 is out of bounds for a list of length 2`, `key "a" is not in the map`), only the last step `m[k] = v` of a map inserts, and `m[k] += 1` keeps its error that asks for a start value. Through a `let` it is the error "`cs` is a `let`, so its elements cannot change" (help: declare it with `var cs = …`), through `?.`, an assignment (`w.c?.n = 5`) or a call of a `mut self` method, `push`, `pop` or `remove` (`o?.inc()`, `cs[0]?.inc()`), it is "an optional chain is read only" (help: read the value with `let Some(value) = … else { … }`, change it, write it back). Copy-on-write holds: a copy made before the change, a captured value included, keeps the old element.
- **`Map<K, V>`** — Deterministic insertion-ordered hash map: `{"en": "Bachelor", "ro": "Licență"}`. Reading, writing and `contains_key` find a key by its hash, in constant time; `remove` keeps the order of the other keys and so takes time in proportion to the keys written after it.
  - Lookup returns `V?`: `labels["en"] ?? "Untitled"`. The index is the one way to read and to write: `labels["de"] = "Bachelor"` on a `var`. There is no `.get(k)` and no `.insert(k, v)`.
- **`T?`** — The **only** empty concept in RustScript (`Some(v)` or `None`), and the only way to write the type: Rust's `Option<T>` is a compile error that says to write `T?`.
  - Supports optional chaining (`user?.profile?.avatar`) and nullish fallback (`lang ?? "en"`).
  - **`T?` and `Result<T, E>` have no methods.** Each thing is written one way: a fallback is `value ?? fallback`, leaving early is `let Some(x) = value else { return ... }`, passing `None` or an `Err` on is `value?`, both cases are a `match`, and "is there a value" is `value != None` (`value == None` for the opposite). For a `Result`, a fallback is `match result { Ok(x) => x, Err(_) => fallback }` and "did it succeed" is `match result { Ok(_) => true, Err(_) => false }`. Rust's `unwrap_or`, `ok_or`, `is_some`, `is_none`, `is_ok`, `is_err`, `map` and the like are compile errors whose help shows the form above.

### Zero `#[derive(...)]` Clutter

Every plain `struct` and `enum` composed of value types automatically supports:
- Structural equality (`==`, `!=`); two `Map`s are equal when they have the same keys with equal values, in any order (iteration stays in insertion order), lists stay order-sensitive; a function is never equal to another, so comparing functions, or values that hold one (a `struct`, `enum`, `List`, ... with a function inside), and using a function type, or a type that holds one, as a `Map` key (a literal, an annotation, a field, an index `m[k]`, `remove`), as the argument of `List.contains` or `Map.contains_key`, or as the key `group_by` returns, are the error "functions cannot be compared" (help: compare the values the functions return); an interface value counts the same, since an implementer may hold a function: `a == b` on two `Named` values, on a `List<Named>` or a struct that holds one is the error "interface values cannot be compared" (help: compare what a method of `Named` returns, as in `a.name() == b.name()`)
- Readable debug formatting (`"${degree}"`)
- Deterministic JSON encoding & strict JSON decoding (`json::encode(v)`, `json::decode<Degree>(raw)`)
- Positional & named SQL row decoding (`Sql.query<DegreeRow>(...)`)

---

## 2. Structs, Enums, `impl` & Value Semantics

### Structs, Defaults, Spread & `let` vs `var`

Fields have explicit types and optional default values. Updating values works cleanly via **TS-style spread** or **local `var` mutation** with Copy-on-Write value semantics:

```rust
pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
    pub active: Bool = true,
}

fn main() {
    // Construction uses defaults automatically:
    let bsc = Degree { id: 1, code: "BSC-CS" } // years = 3, active = true

    // Functional update (TS-style spread):
    let honors = Degree { ...bsc, years: 4 }

    // Imperative local update (value semantics — `bsc` is untouched):
    var draft = bsc
    draft.years = 4
    println("${honors.years} ${draft.years} ${bsc.years}") // 4 4 3
}
```

Closures capture values too. A closure may read variables of the enclosing function, but changing one (`count += 1`, `items.push(x)`, `row.n = 2`, `m[k] = v`) is a compile error, because the change would only reach the closure's copy. Return the new value instead and assign it outside (`count = next(count)`), or use `.fold(...)`.

### `impl` Dot-Methods (Without Trait-Bound Soup)

Attach methods directly to `struct` and `enum` types for IDE autocomplete and left-to-right readability:

```rust
pub struct Degree { pub id: Int, pub code: String, pub years: Int = 3, pub active: Bool = true }
impl Degree {
    pub fn badge(self) -> String {
        "${self.code} (${self.years}y)"
    }

    pub fn extend(mut self, extra_years: Int) {
        self.years = self.years + extra_years
    }
}

fn main() {
    var d = Degree { id: 1, code: "BSC-CS" }
    d.extend(1)
    println(d.badge()) // "BSC-CS (4y)"
}
```

### Interfaces & Explicit Implementations (`interface` & `impl Interface for Type`)

RustScript v0.2 introduces interfaces with explicit implementations. Interfaces define a contract of methods; a type satisfies an interface only through an `impl Interface for Type`, never by having methods of the same shape. Unlike Rust trait objects requiring dynamic dispatch and `Box<dyn Trait>` indirection, RustScript interfaces are usable directly as first-class value types (`mailer: Mailer`) and enable pure test fakes with fewer or zero ambient `!Capabilities`:

```rust
use std/http::{Http, Error}

pub interface Mailer {
    fn send(self, to: String, body: String) -> Result<(), Error> !Http
}

pub struct SmtpMailer {
    pub endpoint: String,
}

impl Mailer for SmtpMailer {
    fn send(self, to: String, body: String) -> Result<(), Error> !Http {
        // Sends email via HTTP POST to smtp service, which answers `204 No Content`
        Http.post_json("${self.endpoint}/send", {"to": to, "body": body})
    }
}

// Test fake needing zero ambient !Http capability:
pub struct FakeMailer {
    pub sent_count: Int,
}

impl Mailer for FakeMailer {
    fn send(self, to: String, body: String) -> Result<(), Error> {
        Ok(())
    }
}
```

### Enums & Flat Discriminated Union Serialization

Sum types carry named fields and serialize automatically to TypeScript-friendly flat `{ "type": "..." }` objects (never awkward nested `{"Paid": {...}}` wrappers). An enum whose variants all carry no data is plain text instead, the variant name as written (`Channel::Email` → `"Email"`, `types.d.ts`: `"Email" | "Post"`), as in SQL; `json::decode<T>` reads it back where `T` expects that enum, and another text or a non-text value is an `Err` that names the field, the value and the variants (`` field `channel`: `Fax` is not a `Channel` (Email, Post) ``). An enum with one variant that carries data keeps the object form for every variant:

```rust
pub enum OrderStatus {
    Pending,
    Paid { receipt_id: String, paid_at: DateTime },
    Refunded { reason: String },
}
```

Serializes directly to JSON:
```json
{
  "type": "Paid",
  "receipt_id": "rcpt_9921",
  "paid_at": "2026-11-28T09:30:00Z"
}
```

And emits directly to `types.d.ts`:
```ts
export type OrderStatus =
  | { type: "Pending" }
  | { type: "Paid"; receipt_id: string; paid_at: string }
  | { type: "Refunded"; reason: string };
```

---

## 3. Control Flow & Error Handling

### `for` Expressions (Goodbye `.into_iter().filter().map().collect()`)

In RustScript, `for x in items { ... }` is an **expression**. When its body evaluates to a value `U`, the loop evaluates to `List<U>`, and `continue` cleanly skips elements:

```rust
pub struct Degree { pub id: Int, pub code: String, pub years: Int = 3, pub active: Bool = true }
fn active_codes(degrees: List<Degree>) -> List<String> {
    // Filter + transform in one readable pass:
    let active_codes: List<String> = for d in degrees {
        if !d.active { continue }
        "${d.code} (${d.years}y)"
    }
active_codes
}
```

When the body ends with a statement or assignment (`()`), `for` behaves as a standard unit loop:

```rust
pub struct CartItem { pub price: Decimal }
fn main() {
let cart = [CartItem { price: 1.00d }]
    var total = 0.00d
    for item in cart {
        total = total + item.price
    }
}
```

A list and a map are looped over **directly**. There are no iterators: `.iter()`, `.into_iter()` and `.collect()` do not exist. Going through a map yields each key with its value, in insertion order; this is the one way to walk a map:

```rust
fn main() {
let totals = { "a": 1 }
    for (name, total) in totals {
        print("${name}: ${total}")
    }
}
```

When only one side is needed, the other is `_`: `for (name, _) in totals`. `totals.keys()` and `totals.values()` (from `std/map`) are lists for other uses (`.len()`, `.join(",")`, `.sum()`).

`for` is the **only loop** in RustScript: there is no `while` and no `loop`. To repeat something n times, loop over a range: `for i in 0..n { ... }`. Writing `while ... { }` or `loop { }` is a compile error that names `for`; because the compiler reads the two words that way where an expression starts, do not use them as names.

### Ranges (`start..end`): the One Way to Repeat

`start..end` is the list of the `Int`s from `start` up to, **not including**, `end`. Both ends are `Int` expressions, and the range is an ordinary expression of type `List<Int>`:

```rust
fn main() {
let items = ["a", "b"]
    for i in 0..3 { print("${i}") }                    // 0, 1, 2
    let doubled = for i in 0..3 {
        i * 2
    } // [0, 2, 4]
    let indexes = 0..items.len()                  // every index of `items`
    println("${doubled} ${indexes}")
}
```

- When `start >= end` the range is empty: `3..3` and `5..2` are `[]`.
- `..` binds looser than arithmetic and tighter than comparison: `0..n - 1` is `0..(n - 1)`. A method call on a range needs parentheses: `(0..n).len()`.
- There is one form only. `..=`, a range without a start or without an end (`..n`, `0..`) and steps are compile errors. Write `start..end + 1` to include the end, and compute any other step inside the loop: `for i in 0..n { let value = first + i * step }`.
- A loop that ends on a condition is a `for` over an upper bound that leaves with `break`: `for attempt in 0..max_attempts { if done { break } }`.
- `break` and `continue` belong to the `for` loop they are written in. Inside a closure they are a compile error ("`break` cannot leave a closure"): return a value from the closure and write `break` in the loop. A `for` loop written inside the closure body has its own `break`.
- **Cost:** a `for` loop directly over a range (`for i in a..b`) counts from `a` to `b` and builds no list, however far apart they are. Everywhere else a range is materialized as a `List<Int>` and takes memory for every element; a range of more than 10,000,000 elements used as a list stops the program with a runtime error.

### `let ... else` Guard Unwrapping

Keep the happy path flat on the left margin without pyramid-of-doom indentation:

```rust
use std/http::{Response, Error}
fn find(raw_id: String) -> Result<Response, Error> {
    let Some(id) = Int.parse(raw_id) else {
        return Ok(http::bad_request("Invalid ID: ${raw_id}"))
    }
Ok(http::json(id))
}
```

### Exhaustive `match` Expressions

The compiler verifies that every `enum`, `Option`, `Result`, boolean, or tuple pattern is handled:

```rust
pub enum OrderStatus {
    Pending,
    Paid { receipt_id: String, paid_at: DateTime },
    Refunded { reason: String },
}
fn describe(status: OrderStatus) -> String {
let message = match status {
    OrderStatus::Pending => "Awaiting payment",
    OrderStatus::Paid { receipt_id } => "Paid (${receipt_id})",
    OrderStatus::Refunded { reason } => "Refunded: ${reason}",
}
message
}
```

List segment patterns make HTTP routing concise and type-safe without regex magic:

```rust
use std/http::{Method, Request, Response, Error}
fn list_degrees(req: Request) -> Result<Response, Error> { Ok(http::json([1])) }
fn get_degree(raw_id: String) -> Result<Response, Error> { Ok(http::json(raw_id)) }
fn route(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Get, ["degrees"]) => list_degrees(req),
        (Method::Get, ["degrees", raw_id]) => get_degree(raw_id),
        _ => Ok(http::not_found("Route not found")),
    }
}
```

An arm that earlier arms without a guard already cover (a literal written twice, anything after `_` or a binding, `[a, b]` after `[a, ..]`, a second `Some(..)`) can never match: the error "this arm can never match" (help: remove it or move it above the arm that covers it). A guarded arm never makes a later arm unreachable. Two `test` blocks of one name in a file are the error "a test named `x` already exists", and a method mocked twice in one `mock` is "`get` is mocked twice in this `mock`".

A pattern takes apart an enum variant (`OrderStatus::Paid { receipt_id }`), a tuple, a list, `Some`, `Ok` and `Err`; a plain struct is read by its fields. `let Point { x } = point` is a compile error whose help is `point.x`.

An `if` without `else` is a statement: its value is `()`. Used as a value (`let x = if c { 1 }`, an argument, a returned value, a field, the last line of a block whose value is read) it is the error "an `if` without `else` has no value" (help: add `else { ... }`); the only places that read the branch of an `if` without `else` for a value are the `${...}` children of an `<Html>` element.

A guard (`Some(n) if n > 5 => ...`) adds a condition to a pattern that can fail; when it fails, the next arm is tried. A guard on a binding or `_` (`x if x > 5 => ...`) is a compile error, because it is an `if`: write `if x > 5 { ... } else { ... }`.

### Honest Errors with `Result<T, E>` and `?`

No exceptions. Any call that can fail returns `Result<T, E>` (`Ok(value)` or `Err(error)`), and `?` unwraps `Ok` or returns `Err` immediately to the caller.

A `Result` cannot be dropped silently: a statement such as `Sql.execute("DELETE ...")` whose value is a `Result` is a compile error. Pass it on with `?`, handle it with `match`, or discard it on purpose with `let _ = ...`. The last expression of a `test` counts as such a statement, because a test has no caller that could look at it: end it with `risky()?` or an `assert_eq(...)`.

A run-time error (division by zero, an index out of bounds in `v[i] = x` or `cs[i].n = x`, a failed `requires` or `assert`, an `Int` or `Decimal` overflow) stops `rsc run` with `runtime error: <message> at file:line:col`, the place of the failing expression (for `requires`, the line of the condition in the declaration).

Habits from other languages each get one error whose help names the RustScript form: `null` and `undefined` (use `None` with a `T?` type), `if x` on an `Int` (`if x != 0`), `===` and `!==` (`==`, `!=`), `.length` (`.len()`), `t.0` on a tuple (`let (a, b) = t`), `1e300` (write the number out), `(x) => x + 1` (`fn(x) { x + 1 }`), `a ? 1 : 2` (`if a { 1 } else { 2 }`), `[.., last]` (the rest of a list pattern comes last), a struct pattern on an interface value (call a method of the interface), `P::get(x)` for a method with `self` (`x.get()`), `xs.map(...)` and `xs.filter(...)` on a base list (`for x in xs { ... }`), and `(Int?)?` (an optional of an optional is not allowed: use a `Result` or an enum). `mock` outside a `test` block is the error "`mock` is only for tests" (help: move this into `test "…" { … }`). A test cannot declare `!Store`, and a default value cannot use a capability: wrap the call in `mock Store { ... } in { ... }`. Assigning to a parameter is told to copy it into a `var`.

Calls nest at most 1000 deep (recursion, closures, methods and `concurrent` tasks all count), in `rsc run`, `rsc test`, a request of `Http.serve` and an embedded VM alike. A deeper recursion stops the program with the runtime error `call depth exceeded 1000 nested calls in ...`; write it as a `for` loop or `.fold(...)` instead.

Arguments are passed by position: `area(2, 3)`. A parameter can have a default (`fn area(w: Int, h: Int = 1)`) and then comes after every parameter without one, so a call leaves out only its last arguments (`area(2)`). A default is a value of its own, resolved where the function is declared (its module's `const`s and enum variants), never against a local of the caller: one that names another parameter (`h: Int = w`) is a compile error ("a default value cannot use another parameter", help: give `h` a constant default or pass it at the call). Writing the parameter's name at the call (`area(w: 2, h: 3)`) is a compile error whose help shows the positional call. The same holds for a method (`p.scale(2)`); a call on an interface value fills the defaults the interface method declares, whatever the implementing method writes.

A server of `Http.serve` takes a time limit in `HttpServer { request_timeout_ms: Some(ms) }` (`None`, no limit, by default; zero or less is an `Err` of `Invalid` kind from `Http.serve`): a request still running after that time is answered `503` with `{"error":"the request took too long"}`, and from then on every capability call of its program, also in the tasks of `concurrent`, is the runtime error `the request ran past its time limit; ...`, so nothing the request does takes effect after the answer (an open `Sql.transaction` rolls back). Code between capability calls is not interrupted.

### Conditions on Arguments (`requires`)

A function or method declares what its arguments must satisfy with zero or more `requires <condition> else "<message>"` lines after its signature (after the return type and effects), before the body. `requires` is a keyword. A bodiless method of a standard contract can have them too, as in `impl String { pub fn split(self, sep: String) -> List<String> requires sep != "" else "..." }`; so can a method of a `capability` (also in the contract of a leaf) and of an `interface`.

```rust
pub fn page(items: List<Int>, size: Int) -> Int
    requires size > 0 else "a page holds at least one item"
{
    items.len() / size
}
```

- **Condition:** a `Bool` made only of the parameters (`self` included), `const`s, literals, `==` `!=` `<` `<=` `>` `>=` `&&` `||` `!` `+` `-` `*` `/` `%` `&` `|` `^` `<<` `>>`, parentheses, fields of parameters and the method `len()`. No other call, no effect, no closure; the message is a plain string literal. Each line has its own condition and message. Anything else is an error at the declaration (a name that is neither: "a `requires` condition can read only the parameters of `f` and `const`s: `limit` is neither").
- **Compile time:** at a call where every parameter a condition reads is a constant expression (a literal, a negative number literal, an operator on constants, a list, map or struct literal of constants, or a name bound by a `let` whose value is such a constant expression; a `var`, a parameter and a `let` of anything else are not constant), the condition is evaluated, with the value of each `const` it reads. If it is false the call is an error `` `page` requires `size > 0` ``, written as in the declaration, and its help is the message. `Decimal` constants are folded too (`-1d`, `0.10d + 0.20d`, `+ - *` exact and checked, comparisons by value; `/` and `%` are not folded). If a read parameter is not constant, nothing is decided at compile time. A condition that divides by a constant `0` (in the declaration, or with the constants of a call) is the error "division by zero in `requires`". A default that breaks its own condition (`size: Int = 0` with `requires size > 0`) is one error at the default in the declaration, and a call that leaves the argument out is not reported again.
- **Run time:** every call checks the lines in order before the body, or before the native code, and stops with `` `page` requires `size > 0`: a page holds at least one item ``. The check belongs to the callee, so calls through closure values are covered.
- The compiler knows nothing about particular library functions: the standard modules declare their rules with `requires`, like any package.
- **Capability methods:** the lines are checked at `Cap.method(...)` before the call reaches the leaf or the arm of a `mock`: a compile error for constants, a run-time stop otherwise, worded `` `Store.save` requires `key != ""`: a key names the entry ``. A test that calls with a bad argument fails like production and an arm never sees such an argument. An arm of a `mock` cannot have a `requires` line: error ``the conditions of `save` come from capability `Store` ``.
- **Interface methods:** the lines of the interface hold for every `impl`: they are checked at a call through the interface type and at a call on a concrete type that implements it, at compile time for constants and at run time otherwise, however the method is reached (dynamic dispatch included). They read the parameter names of the interface, and a message names the method with the interface, as for a capability: `` `Shape.scale` requires `factor > 0.0` ``. A method of `impl Interface for Type` cannot have a `requires` line: error ``the conditions of `scale` come from interface `Shape` ``.

---

## 4. Strings, Inline SQL & Native `<Html>` Views

### `${expr}` String Interpolation & Auto-Trimmed `"""` Strings

- Strings interpolate `${expr}`, so `{` and `}` in JSON snippets or CSS never require escaping.
- Interpolation is the one way from a value to text: `"${count}"`, `"${price.round(2)}"`. Numbers and `Bool` have no `.to_string()`.
- A text is built piece by piece with the same interpolation: `out = "${out}${line}\n"` in a loop appends to `out` in place, so building a long text takes time in proportion to its length; there is no separate string builder.
- A value is shaped in the interpolation by a method of the value, never by a format string: a width with `"${name}".pad_end(12)` and `"${n}".pad_start(6, "0")` (`use std/text`; it pads in front of a minus sign, so a number that can be negative is padded as `"${n.abs()}"` after its sign), digits with `f.to_fixed(2)` or `d.round(2)`, a base with `n.to_base(16)`, a time with `at.format(layout, zone)`, and a text in quotes with its escapes, as a list shows it, with `text.quote()`.
- Triple-quoted `"""` multiline strings automatically strip common leading indentation based on the closing `"""`:

```rust
fn main() {
    let sql = """
        SELECT id, code, years
        FROM degree
        WHERE years >= ?
        ORDER BY code ASC
        """
    println(sql)
}
```

### Characters and Parts of a String

With `use std/text`, `text.chars()` is the `List<String>` of the characters of `text`: one element per character (Unicode scalar value), each a one-character `String`. `"héllo".chars().len()` is `5`, the same as `"héllo".len()`. There is no separate character type.

```rust
use std/text

fn main() {
    let text = "héllo"
    for c in text.chars() { print(c) }   // the one way through the characters
    println(text.slice(1, 3))            // "él": characters 1 up to, not including, 3
    println("${text.index_of("l")}")     // Some(2): positions count characters
}
```

- `for c in text` is a compile error that names `for c in text.chars()`.
- `text.split(separator)` `requires sep != ""` (see Conditions on Arguments). `text.split("")` is a compile error and an empty separator that only shows up at run time is a runtime error; both point to `text.chars()`.
- `text.is_letter()`, `is_digit()`, `is_whitespace()`, `is_upper()`, `is_lower()` and `is_punctuation()` are `true` when the text has at least one character and every character is of that Unicode class (`is_digit` is the decimal digits of any script, `is_punctuation` the general category P); `""` is of no class. `text.code_points()` and `String.from_code_points(points) -> String?` go between a text and its Unicode code points; a number that is not a Unicode scalar value gives `None`.
- `text.quote()` is the text as a RustScript string literal, the way interpolation shows a text inside a list or struct: in quotes, with `\"`, `\\`, `\n`, `\r`, `\t`, `\${` and `\u{...}` for other control characters. `literal.unquote()` reads such a literal back as a `String?`, `None` when it is not one (no quotes around it, an unknown escape, a `"` or `${` left unescaped); `text.quote().unquote()` is `Some(text)`.
- Every position, length and width of `std/text` counts characters, as `len` does: `index_of`, `last_index_of`, `slice`, `pad_start`, `pad_end`. A character is a Unicode scalar value, not what a reader sees as one letter: `"e\u{301}"` (an `e` and a combining accent) has two.
- `text.slice(start, end)` is the part from character `start` up to, not including, `end`; `end` defaults to the end of the text, and an `end` past it stops there. A negative `start` or an `end` before `start` breaks its `requires`.
- A limit that defaults to "all" (`split(sep, limit)`, `replace(from, to, limit)`) and the end of `slice` default to the largest `Int`; `trim(chars)`, `trim_start(chars)` and `trim_end(chars)` default to the characters Unicode calls white space.

### Built-in `<Html>` Expressions

`<Html>` literals construct structured, XSS-escaped `Html` values using the exact same `${expr}`, `if`, and `for` expressions as the rest of the language:

```rust
pub struct Degree { pub id: Int, pub code: String, pub years: Int = 3, pub active: Bool = true }
impl Degree { pub fn badge(self) -> String { self.code } }
pub fn DegreeCard(degree: Degree, title: String) -> Html {
    <article class="card" data-code=${degree.code}>
        <h3>${title}</h3>
        <span class="badge">${degree.badge()}</span>
        ${if degree.years > 3 {
            <small class="honors">"Extended Track"</small>
        }}
    </article>
}
```

- Interpolating a `String` (`${title}`) **escapes HTML entities automatically**.
- Interpolating an `Html` or `List<Html>` (`${for d in degrees { DegreeCard(d, "...") }}`) **composes without double-escaping**.
- An element starts where `<` is directly followed by a tag name (`<p`, `<DegreeCard`); any other `<` at the start of an expression is an error.
- An attribute whose name starts with `on` takes no interpolated value (error: "an event handler attribute takes no interpolated value", help: set the handler in a script file and pass data through a `data-` attribute). In `href`, `src`, `action`, `formaction`, `poster`, `cite`, `srcset` (first URL) and `xlink:href`, an interpolated value that is not relative and whose scheme is not `http`, `https`, `mailto` or `tel` is rendered as `#`; the scheme is read case-insensitively after dropping spaces and control characters.
- `html.render()` returns the escaped markup as a `String`; it is the only method of `Html` and the way to inspect a view in a test.

### Seamless Frontend Interop (`Http.static_file` + `types.d.ts`)

Building a rich SPA in Svelte, React, or Vue? Serve your built bundle from the last arm of the handler, after the API routes: `_ => Ok(Http.static_file("web/dist", req) ?? http::not_found())` answers a file of the folder, and `index.html` for a path without an extension, so the router of the SPA gets its routes. `rsc build --static web/dist` bundles the folder into the executable, where `Http.static_file("web/dist", req)` reads the bundled copy (the folder is named as it was given to `rsc build`), and `rsc dev` and `rsc run` read it from disk. Import the compiler-generated `./.rsc/types.d.ts` directly in TypeScript for 100% shared backend/frontend types.

---

## 5. Modules, Capabilities (`!Sql, !Http`), Concurrency & Testing

### `const`

A top-level item `const MAX: Int = 10` (`pub const MAX: Int = 10` for other modules) names a value known when the program is compiled. The type is required (`const MAX = 10` is the error "`const MAX` needs its type"). The value is a literal, a unary or binary operator on constants, another `const`, or a list, map, tuple, struct or enum literal (also `Some(..)`, `Ok(..)`, `Err(..)` and `None`) of constants; a cycle of `const`s is an error that names the cycle, and anything else (a call, a capability, a name that is not a `const`) is the error "a `const` holds a value known when the program is compiled". The value is worked out when the program is compiled with checked arithmetic: one that overflows or divides by zero is an error at the `const` ("the value of `BIG` overflows an `Int`", "the value of `D` divides by zero", the same for `Decimal`). A `const` is used by its bare name inside its module and as `limits::MAX` from another module after `use limits`, under the rules functions follow for `pub`, `use` and qualification (a private one is "const `MAX` is private to module `limits`"; it is never imported by name). Assigning to one is the error "`MAX` is a `const`" (help: copy it into a `var`). A `requires` condition may read a `const`, and `requires` folding and parameter defaults treat a `const` as a constant, and a `const` may be a default value. A name that starts with an upper-case letter is read as an enum variant in a pattern, so `let STEP = 100` is one error ("`STEP` is a `const`, so `let STEP` cannot bind it" when a `const` has the name, otherwise "`STEP` starts with an upper-case letter, so a pattern reads it as an enum variant"; help: pick another name, as in `let step = 100`); in any other pattern (`for X in xs`, `let (A, b) = pair`) it is the same one error, and the name is bound anyway, so its uses and the pattern are not reported again. A parameter of a function, a method or a closure cannot take the upper-case name of a `const` either (`fn f(N: Int)`): "`N` is a `const`, so the parameter `N` cannot bind it" (help: pick another name, as in `n: Int`). A `const` inside a function is the error "a `const` is a top-level item".

### Generic Bounds (`Equatable`, `Ordered`)

A function or an `impl` takes type parameters, each with at most one bound: `fn max<T: Ordered>(a: T, b: T) -> T`, `fn has<T: Equatable>(items: List<T>, x: T) -> Bool`, `impl<T: Ordered> Box { ... }`, and on a method (`fn lower<U: Ordered>(self, ...)`). `Ordered` implies `Equatable`; these are the only bounds, and a struct, enum or interface declaration takes none (error "a generic type takes no bound"). `Equatable` holds for every type without a function or an interface value inside, however deep (a generic struct or enum holds it when its type arguments and the fields they give do); `Ordered` holds for `Int`, `Float`, `Decimal`, `BigInt`, `String`, `DateTime`, `Date` and `Duration`, exactly what `<` accepts. In a body, `==` and `!=` on a `T` (or a type that holds one) without a bound is the error "`T` may not be comparable" (help: write `<T: Equatable>`), and `<`, `>`, `<=`, `>=` without `Ordered` is "`T` may not be ordered" (help: write `<T: Ordered>`); the same holds for the standard methods that compare elements (`contains`, `contains_key`, `group_by`, `sort_by_key`) called on a `List<T>` or `Map<T, ...>`. At a call, a type that does not hold the bound is the error "`max` needs `T: Ordered`, and `Point` cannot be ordered" (help: compare a field instead, e.g. `max(a.x, b.x)`) or "`eq` needs `T: Equatable`, and `fn(Int) -> Int` cannot be compared" (help: compare the values the functions return). A generic function used as a value (`apply(lt)`, `let e = eq`) holds its bounds for the types it is given there: `apply(lt)` with `f: fn(Bool, Bool) -> Bool` is "`lt` needs `T: Ordered`, and `Bool` cannot be ordered" (help: use `lt` where `T` is an `Int`, `Float`, `Decimal`, `BigInt`, `String`, `DateTime`, `Date` or `Duration`). The standard methods carry their bounds in their contracts (`contains`, `dedupe` and `index_of` need `T: Equatable`, `binary_search`, `is_sorted`, `min` and `max` `T: Ordered`, `contains_key` and `group_by` `K: Equatable`, `sort_by_key`, `heap_push` and `heap_pop` `K: Ordered`). A bound that is an interface is the error "a generic takes only `Equatable` or `Ordered` as a bound" (help: take the interface as the parameter type: `fn f(x: Named)`).

### Modules & Explicit `use`

A package has modules, and a module is a folder. Zero `mod.rs` files.

```text
src/
  main.rsx          the root module: the entry of the package (`main`)
  billing/
    invoice.rsx     module `billing`
    fees.rsx        module `billing` as well: the files of a folder see each other
    tax/
      rates.rsx     module `billing/tax`
```

<!-- ignore: imports the modules billing and billing/tax, which are folders of a project, not one file -->
```rust,ignore
// src/main.rsx
use billing::{Invoice}   // a type of another module is imported by name
use billing/tax          // a nested folder; it is called by the last part of its path

pub fn main() {
    let invoice: Invoice = billing::first()   // a function is called through its module
    println("${billing::total([invoice])} ${tax::rate()}")
}
```

- **A Function Is Called Through Its Module:** `billing::total(...)` after `use billing`. `::` goes into a module, `.` is a call on a value, a type or a capability, so the call says where the function lives, and a local value may have the name of a module (`let user = user::find(id)?`, then `user.name`). A function is passed as a value the same way: `items.sort_by_key(maths::double)`.
- **A Type Is Imported by Name:** `use billing::{Invoice, Status}`, then `Invoice` and `Status::Paid`. The braces hold types, enums, interfaces and capabilities, never functions. Methods come with the type and need no import.
- **One `use` Line per Module and File:** `use billing` or `use billing::{Invoice}`; either makes `billing::` usable. A `use` line counts for the file it is in.
- **`pub` Means Visible Outside Its Folder:** the files of one folder see each other's functions and types without `use` and without `pub`; another module sees only what is `pub`. Inside `billing`, its own function is `total()`, not `billing::total()`.
- **A Field or a Method Without `pub` Stays in Its Module:** another module cannot read or assign the field, name it in a struct literal or in a spread update (`{ ...base, f: x }`), or call the method; it is the error "field `f` of `Point` is private to its module" (help: add `pub` to the field, or use a `pub` method of `Point`) or "method `Point.norm` is private to its module" (help: add `pub` to the method). A struct literal outside the module that leaves out a private field without a default is the error "`Point` has private fields, so it is built inside its module"; a spread update that names only `pub` fields copies the private ones. The methods of an `impl Shape for Circle` are as visible as `Shape`, and `pub` on one is an error. A type has one method of a name, so a method of `impl Shape for Circle` and a method of `impl Circle` cannot share a name (`` `Circle` has two methods named `area` ``, help: rename the method in `impl Circle`), and an interface is implemented once for a type (`` `Shape` is already implemented for `Circle` ``). Enum variants and their fields have no privacy. `json::decode`, `json::encode`, the decoding of SQL rows and the TypeScript types handle every field, whether it is `pub` or not. A type without `pub` cannot be named in a `pub` signature: the error "`leak` is `pub` but uses `Secret`, which is private to its module" (help: add `pub` to `Secret`) sits at a `pub fn`, a `pub const` (its type), a `pub` method or a method of a `pub interface` that has it in a parameter or the return type, at a `pub` field of a `pub` struct, or at a `pub enum` whose variant payload has it (`` `Shape` is `pub` but uses `Secret`, ... ``), also inside `List<...>`, `Map<...>`, `T?`, tuples and function types; a `pub` method of a private type is not reachable and is fine. A single file is one module, so nothing changes for it.
- **Methods that a Module Adds to a Type:** `impl String { pub fn shout(self) -> String { "${self}!" } }` (and `impl<T> List`, `impl<K, V> Map`, or for one instantiation `impl List<String>`, `impl<V> Map<String, V>`) in a module gives a built-in type a method. A file calls it only if it has a `use` line for the module (or belongs to it); outside its folder the method needs `pub`; without the import the call is a "no method" error whose help names the module. A module cannot declare a method the base keeps, and two imported modules adding the same method to one type clash at the call. A method name can be declared in several `impl`s of one type for instantiations that do not overlap (`impl List<Int>`, `impl List<Float>`); the call picks the `impl` matching the receiver, `impl`s of one module that overlap are an error at the declaration, and a receiver that none matches is the error "`sum` is a method of `List<Int>`, `List<Float>` and `List<Decimal>`, not of `List<String>`". `std/list`, `std/map` and `std/text` are the standard modules that do this: the base keeps `len`, `push` and `pop` of a list, `len` and `remove` of a map, `len` of a text.
- **The Root Module:** the files directly in `src/` are the entry of the package. No folder can import them, so what several modules need lives in a folder of its own. A project without folders is one module: its files see each other and need no `use`.
- **Packages:** a package listed under `[dependencies]` in `rsc.toml` is called by its name. `use labels` and `labels::shown(...)` reach the code directly in its `src/`, `use labels/render::{Badge}` and `render::badge(...)` one of its modules. A native leaf is a package too (see section 7): its contract files are its modules, its plain functions are called as `slug_leaf::slugify(...)`, and its types and capabilities are imported by name (`use slug_leaf::{Slug}`), like those of a standard module (`use std/sql::{Sql}`).
- **Modules May Import Each Other,** also in a circle.
- **One Name, One Meaning:** two functions, or two types, with one name in a module are a compile error that points at both ("function `total` is defined twice"); a `const` and a function, or a type and an interface, say what the two are ("a `const` and a function are both named `N`"). Two modules may use the same name. In one file, two imported modules with the same last folder name, or two imported types with the same name, are an error that names both.
- **A Folder Name Is a Name:** a folder with `.rsx` files is written in code, so it is spelled like a function name (`tax_rates`, not `tax-rates`), is not a keyword, and is neither `std` nor the name of a dependency.
- **Every `use` Line Is Checked:** a line that names no module of the project, no declared package and no standard module is a compile error that lists the modules there are; so are `use std::fmt;`, `use decimal::Decimal` and `use std/math::{Math}` (not a standard module). Wildcard `use foo::*` is forbidden. The names in the braces are checked too: `use std/sql::{Sql, Query}` and `use billing::{Invoce}` are errors that list what the module has.
- **The Compiler Says What to Write:** each of these is one error whose help shows the `use` line and the call: a name that only another module has (`total()` → "add `use billing` and call it as `billing::total(...)`"), a function in the braces (`use billing::{total}`), a type written through its module (`billing::Invoice`), a dot after a module (`billing.total()`), a call without the `use` line, a private item, `use billing::tax` for the folder `billing/tax`, a capability of a leaf or of another module, and a type or capability of a standard module, that the file does not import, a second `use` line for one module, and a `mock` of a module or of one of its functions.
- **Rust Type Names Point to the RustScript Type:** `HashMap`/`BTreeMap` (`Map<K, V>`), `Vec`/`VecDeque` (`List<T>`), `Option<T>` (`T?`), `i8`...`i64`, `u8`...`u64`, `isize`, `usize` (`Int`), `f32`/`f64` (`Float`), `bool` (`Bool`), `str`/`string`/`char` (`String`) are not types. Used as a type or as a value, each is an error whose help names the RustScript type (`let m: HashMap<String, Int>` → "write `Map<String, Int>`"), and `Vec::new()` / `HashMap::new()` are answered with the empty literals `[]` and `{}`.
- **No Constructors for Empty Values:** an empty list is `[]`, an empty map `{}`, an empty string `""`, with the type on the binding where it cannot be inferred (`var totals: Map<String, Int> = {}`). `List::new()`, `Map::new()`, `String::new()` and their `.new()` spellings are compile errors that say so.
- **Built-in Types Need No Import:** `Int`, `Float`, `Decimal`, `BigInt`, `Bool`, `String`, `Bytes`, `DateTime`, `Date`, `Duration`, `Zone`, `Html`, `List<T>`, `Map<K, V>`, `T?` and `Result<T, E>` are always available. A `use` line in the shape of another language (`use decimal.Decimal;`, `use std::collections::HashMap;`) is a compile error that says so.

### Capability Leafs (`capability` & `!`)

Host side effects are declared as capabilities inside Leaf contracts:

<!-- ignore: the contract of std/sql, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// Inside `std/sql` Leaf signature contract:
pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
    fn execute_batch(sql: String) -> Result<(), Error>
    fn transaction<T>(body: fn() -> Result<T, Error>) -> Result<T, Error>
}
```

`Sql.transaction(body)` runs `body` between `BEGIN` and `COMMIT`: `Ok(v)` commits and is `Ok(v)` (a failing commit is an `Err` with the SQLite message, after a rollback); `Err(e)`, also from `?`, rolls back and is `Err(e)` unchanged; a runtime error rolls back and then propagates. The effects of the body are required of the caller, as for every function passed to native code (see "A Function Type Lists Its Effects" below). While a body runs, `Sql` calls from outside it (other requests of `Http.serve`) wait until it ends; the `concurrent` tasks the body starts belong to it. A `Sql.transaction` inside a body is ``Err("`Sql.transaction` is already open; call the inner work directly")`` and leaves the open one alone. `Sql.execute_batch` inside a body is part of the transaction. This structure belongs to `Sql.transaction` alone: a method named `transaction` of any other capability is called and mocked like every other method.

Any function calling `Sql.*` (or calling another `!Sql` function) must declare `!Sql` in its signature:

```rust
use std/sql::{Sql, Error}

pub fn count_degrees() -> Result<Int, Error> !Sql {
    let Some(n) = Sql.query_optional<Int>("SELECT COUNT(*) FROM degree")? else {
        return Ok(0)
    }
    Ok(n)
}
```

#### A Function Type Lists Its Effects

A function type lists the effects of calling it after its result, as a signature does: `fn(String) -> Bool !Fs`. A named function used as a value has the effects of its signature, a closure those of the capabilities its body uses. A function value fits a function type only when the type lists every effect the function has, so a function without `!Fs` can never read a file through a value it was handed. Assigning a `!Fs` function to a `let f: fn() -> Bool`, passing it to a parameter `fn() -> Bool`, storing it in such a field or returning it from `-> fn() -> Bool` is the error "this function uses capability `Fs`, which the function type `fn() -> Bool` does not allow" (help: add `!Fs` to the function type, as in `fn() -> Bool !Fs`, so whoever calls it must have the effect too). Calling a value of type `fn() -> Bool !Fs` needs `!Fs`, so a function that takes one declares the effect too. A pure function fits every function type. A function type that takes a function is checked the other way round for that parameter: a `fn(fn() -> Bool) -> Bool` cannot stand for a `fn(fn() -> Bool !Fs) -> Bool`, since it would call the `!Fs` function it is handed as a pure one.

Native code is the one place a function argument keeps effects its parameter type does not list: a function passed to a method of a capability or to a function or method of a standard module (`Sql.transaction`, `State.update`, `Http.serve`, `Net.serve_tcp`, `http::sse_stream`, `items.find(...)`, `items.sort_by_key(...)`) is called by that code itself and never handed to other RustScript code, so its effects are required of the caller, where the call is written. `concurrent`, `concurrent_each` and `fuzz` do the same.

#### A Call Says Whether It Has an Effect

A standard module declares two kinds of things:

- **What touches the outside world is a method of its capability:** `Http.get(url)`, `Sql.query<T>(...)`, `Crypto.random_token()`. The function that calls it says `!Http`, and a test replaces it with `mock`.
- **What only computes is a function of the module,** called through it like a function of any other module: `http::json(body, 201)`, `crypto::hash(data)`, `json::decode<Degree>(raw)`. It needs no `!`, and a test calls it as it is.

So `Capability.method(...)` at a call always means an effect, and `module::function(...)` never does.

```rust
use std/http::{Http, Request, Response, Error}
use std/json

pub struct Degree { pub code: String }
pub fn mirror(req: Request) -> Result<Response, Error> !Http {
    let upstream = Http.get("https://api.internal${req.path}")?     // effect: `!Http`
    match json::decode<Degree>(upstream.body) {                     // no effect
        Ok(degree) => Ok(http::json(degree)),                       // no effect
        Err(error) => Ok(http::bad_request(error.message)),
    }
}
```

`use std/http` makes `http::` usable; the braces hold the types and the capability a file names (`use std/http::{Request, Response}`), never a function. Each other spelling is one error whose help shows the call to write: a function on the capability (`Http.json(body)` → "write `http::json(body)`"), a capability method through the module (`http::get(url)` → "write `Http.get(url)`"), a dot after the module (`http.json(body)`), a call without the `use` line, and a `mock` of a function.

#### The 26 Standard Modules

RustScript ships with 26 standard modules covering core data, networking, file I/O, OS integration, and system utilities:

| Module | Functions (no effect) | Capability (effect) |
| :--- | :--- | :--- |
| **`std/sql`** | — | `!Sql`: parameterized SQLite queries (`Sql.query<T>`, `Sql.query_optional<T>`, `Sql.execute` for one statement, `Sql.execute_batch` for several without parameters, `Sql.transaction(body)` to commit or roll back together) with zero-boilerplate struct row decoding; a cell decodes only into a value that holds it exactly (no fractional `REAL` into `Int`, no `REAL` into `Decimal`, `Bool` from 0/1 or `"true"`/`"false"`), a `Decimal` and a `BigInt` are stored as TEXT, and an enum whose variants carry no data is stored as TEXT holding the variant name and read back from it (another text is an `Err` that lists the variants; an enum with a variant that carries data is a compile error as a parameter or a decoded type); a call that breaks a `UNIQUE` or `PRIMARY KEY` constraint is an `Err` of kind `Conflict` whose message, `a row with the same unique key already exists`, names no table or column (the SQLite text goes to standard error). |
| **`std/http`** | Response builders `http::json`, `html`, `text`, `bytes`, `bad_request`, `not_found`, `redirect`, `sse`, `sse_stream` (a status outside 100–599 is a runtime error, as is building or changing a `Response` with one, at the place it is built); `http::parse_query` (URL-decoding, as used for `Request.query`; `Request.segments` are percent-decoded too, and header names are lowercase) and `http::parse_multipart`; `http::build_multipart(parts) -> (String, Bytes)` writes an upload body with its content type, `http::content_type_of(file_name) -> String?` and `http::extension_of(content_type) -> String?` map extensions and content types. `http::forward(req, base_url) -> ClientRequest` is a request sent on to another server, for a route that reads or changes the answer (`Http.send(http::forward(req, base))`, whose body comes whole): method, query, body and headers kept, the path added to that of `base_url`, `host`, `content-length` and the headers of the connection left behind, `redirects: 0`, and `x-forwarded-for` (the IP of `Request.remote_addr` appended to the incoming value), `x-forwarded-host` (the incoming `host`) and `x-forwarded-proto` (`https` when `Request.secure`) set; a response `Http` receives has no headers of its connection. `Request.remote_addr` is the client's `ip:port` and `Request.secure` whether it came over TLS (`""` and `false` for a request a test builds). `http::dump_request(req) -> String` and `http::dump_response(res) -> String` are the HTTP/1.1 wire text of a request (`host` first) and a response (`set-cookie` per line, `content-length` added unless given), bodies as UTF-8; `http::dump_client_request(request: ClientRequest) -> String` is the text `Http.send` writes (Go `DumpRequestOut`), in its order: `content-length` of a non-empty body, `user-agent: rsc/<version>`, `accept: */*`, `host` and the `authorization` of `user:password@` in the URL unless the request sets them, then its headers and `accept-encoding: gzip` unless it sets an encoding or a range; header names lowercase. A cookie jar is the value `CookieJar { cookies: List<Cookie> }` (`Cookie { name, value, domain, host_only, path, expires_ms: Int?, secure, created_ms }`): `http::store_cookies(jar, url, res, now_ms) -> CookieJar` stores the `set_cookies` of a response to `url` and `http::cookie_header(jar, url, now_ms) -> String` is the `cookie` header of a request to `url` (`""` for none), by RFC 6265: `Domain` must contain the host (then subdomains match too; without it the host only), `Path` matches whole segments and defaults to the folder of the URL path, `Max-Age` wins over `Expires` (dates in the RFC 6265 forms), an expired cookie removes the one of its name, domain and path, `Secure` cookies go over `https` only, longer paths first, then older; a URL without `scheme://host` stores nothing and matches nothing; public suffixes are not checked. A server is a call of `main`: `Http.serve(handle: fn(Request) -> Result<Response, Error>, server: HttpServer = HttpServer {}) -> Result<(), Error>` (see the capability column) answers every request with `handle`, each in a VM of its own. An `Err` of `handle` is answered by the `kind` of the outermost error (its causes are never sent): `Invalid` is a `400`, `NotFound` a `404` and `Conflict` a `409`, with the body `{"error":"<message>"}`, except that an error of `Fs` or `Proc`, which names a path, program or folder of the server, is sent with the text of its status (`not found`, `invalid request`, `conflict`); an `Err` of kind `Internal` or a runtime error is a `500` with the body `{"error":"internal error"}`; the server log gets the message of each, with every cause, and the place of a runtime error as `file:line:col`; a method `Method` has no variant for is a `405`. With `HttpServer { tls: Some(HttpTls { certificate, key }) }`, paths of PEM files, the server answers HTTPS only and speaks HTTP/2 with a client that picks `h2` in the TLS handshake (ALPN), HTTP/1.1 with any other; plain HTTP is HTTP/1.1 only. The handler, the body limit, the request timeout, SSE, cookies and the graceful stop are the same over both, and the `host` header of an HTTP/2 request is its authority. The certificate and key files are read again at the first handshake after either changed (time or size), so a renewed certificate needs no restart; a changed pair that cannot be read or does not fit is logged as an error and the previous one is served. With `HttpTls { client_ca: Some(path) }`, a PEM file of certificate authorities, the server requires every client to prove itself with a certificate one of them signed (a client without one fails the handshake) and `Request.client_cert: Bytes?` is that certificate as DER; it is `None` without it. | `!Http`: the client (`Http.get` and `Http.delete`, which answer with any status, and `Http.post_json`, `Http.put_json` and `Http.patch_json`, which send `body` as JSON, decode a `2xx` body into `R` (an empty one into `R = ()`, written or inferred) and are `Err` otherwise; all take `headers` and `timeout_ms = 30000`), `Http.send(ClientRequest { method, url, body: Bytes, headers, timeout_ms, redirects = 5, tls, trace = false })` sends any method and body, follows up to `redirects` redirects (`0` answers with the `3xx`), with `trace: true` gives the response `timings: Timings?` (otherwise `None`; Go `net/http/httptrace`): `Timings { dns_ms: Float, connect_ms: Float?, tls_ms: Float?, first_byte_ms: Float = 0.0, headers_ms: Float, total_ms: Float, reused: Bool = false }`, the moment each hook would fire in milliseconds since the call started, so they come in order: lookup done, TCP connection up, TLS handshake done (`None` for plain `http`), first byte of the answer, status line and headers read, body read; a call with redirects reports its last request, and `reused` is `true` when that request went out on a connection an earlier request of the call left open, which then has no `connect_ms` or `tls_ms` (no connection outlives a call), and checks TLS against `tls.root_certificates` in place of the built-in roots, proves the client with `tls.client_certificate`/`client_key`, takes no TLS version below `tls.min_version: TlsVersion = Tls12` (`Tls13` for 1.3 only; cipher suites are the rustls defaults) and takes any certificate only with `tls.insecure_accept_any_certificate`; PEM that holds no certificate or key is `Invalid`, `Http.proxy(req, base_url) -> Response` is the route of a reverse proxy that answers with what the server there answers: it sends `req` as `http::forward` builds it, answers with the upstream status and end-to-end headers at once and streams the upstream body to the client as it arrives (bounded buffering, so a slow client slows the upstream read; an SSE stream goes event by event) encoded as the upstream sent it (a gzip or br body keeps its bytes and its `content-encoding`, where `Http.send` decodes a gzip body and drops `content-encoding` and `content-length`), with `body` left `""`; the request body goes upstream as the client sends it, not read first (with the client's `content-length`, else chunked in pieces of up to 16 KB), while `req.body` and `req.raw_body` stay the whole body for a route that reads them before or after, and a body past the server's body limit still answers `400`; an upstream that cannot be reached is a `502` with an empty body and the cause in the log; it waits 30 s for the connection and has no read timeout; under `mock Http` it answers with the whole-body `Response` the mock gives; `Http.static_file(dir, req) -> Response?`, which answers a file of the folder `dir` by `req.path` (`index.html` for `/` and for a path without an extension; `None` when there is none, and for a path that leaves the folder), reading the copy that `rsc build --static <dir>` bundled when `dir` is the folder given there; and `Http.serve(handle, server: HttpServer = HttpServer {}) -> Result<(), Error>`, the server: `HttpServer { address = "127.0.0.1:3000", tls: HttpTls? = None, body_limit = 10485760, request_timeout_ms: Int? = None }` (`HttpTls { certificate, key, client_ca: String? = None }`, paths of PEM files); it binds `address` (port `0` for one the system chooses; in use is `Conflict`, not of this machine `Invalid`; TLS files that cannot be read and a `body_limit` or `request_timeout_ms` below 1 are `Invalid`), logs `serving HTTP address=http://127.0.0.1:3000` at `info`, answers every request with `handle` in a VM of its own (a request body over `body_limit` is a `400`), and returns `Ok(())` on Ctrl-C or `SIGTERM` after it answered the requests already running; the signal stops every server of the program at once (`Net.serve_tcp` and `Net.serve_udp` too) and the program goes on after the call; a second signal while handlers run ends it. Servers run next to each other and next to other work with `concurrent`; `Http.serve` inside a request is a runtime error of that request, as is a call from inside the runtime of a server. Under `mock Http` the arm `serve(handle, server)` gets the handler and the server. |
| **`std/json`** | Zero-`#[derive]` JSON codecs (`json::encode(value, indent = "")`, which puts every element on a line of its own for an `indent` such as `"  "`, `json::decode<T>(raw) -> Result<T, Error>`) and dynamic `json::parse(raw) -> Result<Json, Error>`. `Json` is the type of a value of unknown shape; `json::encode` writes it as the JSON it holds. Control characters are written as `\u00XX`; encoding a `NaN` or infinite `Float` is a runtime error; a missing field gets its declared default; a decode error names the path of the field it is about (`` field `items[0].tags[2]`: expected Int, got "c" ``) and has the kind `Invalid`. A `Patch<T>` field (`enum Patch<T> { Absent, Null, Set(T) }`, imported with `use std/json::{Patch}`) follows JSON Merge Patch (RFC 7386): decoded, a missing field is `Absent`, `null` is `Null` and any other value is `Set(T)`; encoded, an `Absent` field is left out of its object, `Null` is `null` and `Set(v)` is `v`. Outside a field `Absent` cannot be decoded and is encoded as `null`. `Patch<T?>` is a compile error, and `Patch` is not a `SqlParam`; `rsc types` writes a `Patch<T>` field as `field?: T \| null`, and a `T?` field, which `json::encode` writes as `null` when it is `None`, as `field: T \| null`: `json::encode` always writes the key of a `T?` field, `null` for `None`, while `json::decode` takes a missing key as `None` as well as `null` when the field declares no default. | — |
| **`std/crypto`** | On `Bytes`: `crypto::hash(data, algorithm = Hash::Sha256)` and `crypto::hmac(key, message, algorithm = Hash::Sha256)` with `Hash::Sha256`, `Sha384`, `Sha512`; `crypto::constant_time_equal(a, b)`; `crypto::hkdf(secret, salt, info, length, algorithm = Hash::Sha256) -> Result<Bytes, Error>` (RFC 5869, `Invalid` past 255 digests); `crypto::verify_password(password, hash) -> Bool`. Other hashes, checksums, PBKDF2, ciphers, keys, signatures and X.509 are the official leaf `crypto_pki`: a call of a function that moved there (`crypto::verify`) is a compile error whose help names the leaf. `crypto::sha256` and `hmac_sha256` are gone: a call is a compile error whose help shows `crypto::hash(Bytes.from_utf8(text)).to_hex()`. | `!Crypto`: Argon2id `Crypto.hash_password(password) -> Result<String, Error>` and CSPRNG `Crypto.random_token(bytes = 32) -> String` (hex). |
| **`std/fs`** | — | `!Fs`: files and folders: `read_text`, `read_bytes`, `write_text`/`write_bytes(path, content, append = false)` (replace, or add to the end), `exists`, `metadata(path) -> Result<FileInfo, Error>` (`size`, `modified: DateTime`, `is_dir`, `mode`: the permission bits; a link answers for its target), `set_mode(path, mode)` (permission bits 0 to 4095, as `chmod`), `link(target, path)` (a symbolic link) and `read_link(path)` (its target; not a link is `Invalid`), `list_dir` (names, sorted), `walk` (every path below a folder, relative, sorted), `create_dir_all`, `remove` (a folder with what it holds), `rename`, `copy` (a file), `temp_dir`, and `create_temp_dir`/`create_temp_file` (new, with a name no other has), and `read_static(path) -> Result<Bytes, Error>` (a file of the `--static` folder of `rsc dev`, or bundled by `rsc build --static`; leaving the folder `Invalid`, missing `NotFound`). An error names the path: a missing path is `NotFound`, one already there `Conflict`, `read_text` of bytes that are not UTF-8 and `copy` of a folder `Invalid`. |
| **`std/env`** | `env::parse_args(args) -> Result<Args, Error>` takes the arguments apart (`Args { flags: Map<String, String>, positional: List<String> }`): `--name=value`, and `--name` as `"true"`, are flags (no `--name value`); `-`, negative numbers and everything after `--` are positional; a flag given twice or a short flag like `-v` is `Invalid`. | `!Env`: process configuration (`get`, `require`, `args` (the arguments of the program after `rsc run app.rsx`, without the command), `cwd`), who and where (`home_dir()`, `user_name()`, `hostname()`, each `Result<String, Error>`, a missing home or user `NotFound`; `user_id()` and `group_id()`, the effective numeric ids as `Result<Int, Error>`, `NotFound` on a system without them; `group_ids() -> Result<List<Int>, Error>`, every group of that user, its own first; `lookup_user(name)` and `lookup_user_by_id(id) -> Result<UserInfo, Error>` (`name`, `id`, `group_id`, `full_name`, `home_dir`), `lookup_group(name)` and `lookup_group_by_id(id) -> Result<GroupInfo, Error>` (`name`, `id`), an unknown one `NotFound`, as is every one off Unix), `exit(status)` (ends the program at once with a status from 0 to 255; a request of a server that calls it fails instead) and the standard input (`read_line() -> String?`, one line without its break for a program that asks and waits, `None` at the end; `read_input() -> Result<String, Error>`, the rest whole for a program input is piped into, `Invalid` when it is not UTF-8), mockable in tests without mutating global env state. Variables are not set: a program run with `Proc.run` gets its own through `env`. |
| **`std/clock`** | — | `!Clock`: wall clock & timers (`now`, `unix_ms`, `sleep_ms`, `monotonic` for elapsed time, `local_zone`), allowing deterministic time travel via `mock Clock`. |
| **`std/proc`** | — | `!Proc`: another program run and waited for: `Proc.run(program, args = [], stdin = "", dir = ".", env = {}, timeout_ms: Int? = None) -> Result<ProcOutput, Error>` (`status`, `stdout`, `stderr`); each argument is handed over as it is, with no shell; `env` adds to the variables of the running program; a status other than 0 is `Ok`; a missing program or folder is `NotFound`, a program past its timeout is stopped and an `Err`. |
| **`std/log`** | — | `!Log`: structured logging (`info`, `warn`, `error`, `debug` with `Map<String, String>` fields) to standard error; `RSC_LOG_LEVEL` (`debug`, `info` default, `warn`, `error`) drops lower levels and `RSC_LOG_FORMAT=json` writes one JSON object per line instead of text; the server's own request errors use the same format. |
| **`std/list`** | Methods of `List<T>` (`prices.sum()`): `all`, `any`, `binary_search`, `chunk`, `contains`, `dedupe`, `find`, `fold`, `group_by`, `heap_pop`, `heap_push`, `index_of`, `is_empty`, `is_sorted`, `join` (`List<String>`), `max`, `min`, `reverse`, `slice`, `sort_by`, `sort_by_key`, `sum` (`List<Int>`, `List<Float>`, `List<Decimal>`). Each returns a new value and leaves the list as it was. Both sorts are stable: equal elements keep their order. The natural order is `items.sort_by_key(fn(x) { x })`; an element is put in at a position with `items.slice(0, i) + [x] + items.slice(i)` and taken out with `items.slice(0, i) + items.slice(i + 1)`. A list is a priority queue through `heap_push(x, key)` and `heap_pop(key)`: `queue[0]` is the element with the smallest key, and `queue = queue.heap_push(job, fn(j) { j.priority })` takes time in proportion to the logarithm of the length. A file has them after `use std/list`. | — |
| **`std/map`** | Methods of `Map<K, V>`: `contains_key`, `is_empty`, `keys`, `merge` (the entries of another map added, its values winning), `values`. The entries as a list are `for pair in totals { pair }`. | — |
| **`std/text`** | Methods of `String`: `capitalize`, `chars`, `code_points`, `contains`, `count`, `ends_with`, `equals_ignore_case`, `index_of`, `is_digit`, `is_empty`, `is_letter`, `is_lower`, `is_punctuation`, `is_upper`, `is_whitespace`, `last_index_of`, `lines`, `pad_end`, `pad_start`, `quote`, `repeat`, `replace`, `slice`, `split`, `split_once`, `starts_with`, `to_lower`, `to_upper`, `trim`, `trim_end`, `trim_prefix`, `trim_start`, `trim_suffix`, `unquote`, `words`. | — |
| **`std/url`** | `url::parse(text) -> Result<Url, Error>` takes a URL apart (`scheme`, `user`, `host`, `port: Int?`, `path` and `fragment` as written, `query: Map<String, List<String>>` with every value of a key) and `url::build(url)` writes it back; `url::parse_query` and `url::build_query` do the same for a query string; `url::escape`/`unescape` for a query key or value (space is `+`), `url::escape_path`/`unescape_path` for one path segment (space is `%20`, `/` escaped); errors are `Invalid`. `Request.query_all` has every value of a repeated query key, `Request.query` the last. | — |
| **`std/math`** | Constants `math::PI`, `E`, `MAX_INT`, `MIN_INT`, `MAX_FLOAT`, `SMALLEST_FLOAT`, `EPSILON`, `INFINITY`, `NAN`; methods of `Float`: `sqrt`, `cbrt`, `pow`, `exp`, `exp_m1`, `log(base = math::E)` (exact on powers of 2 and 10 in those bases), `log_1p`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, `hypot`, `is_nan`, `is_infinite`, `is_finite`, `to_bits`, and `math::float_from_bits(n)`. They follow IEEE 754: an argument outside the domain is `NaN`, a result too large an infinity, never a runtime error. Methods of `Int` on its 64-bit two's complement pattern for what the bit operators (see [Operators](#operators-and-precedence)) leave out, which never overflow: `shift_right_unsigned(count)` (`>>` with zeros coming in instead of the sign bit; a count of 64 or more gives `0`, a negative count is an error), `rotate_left(count)` (negative rotates right), `count_ones`, `leading_zeros`, `trailing_zeros`, `bit_length`, `reverse_bits`, `reverse_bytes`. Methods of `BigInt`: `pow(exponent)`, `to_base(base)` and `to_int() -> Int?`. | — |
| **`std/random`** | — | `!Random`: `Random.int(start, end)` (from `start` up to, not including, `end`, which must be greater), `Random.float()` (from 0.0 up to, not including, 1.0), `Random.choice(items) -> T?` (`None` for an empty list), `Random.shuffle(items)` and `Random.bytes(count) -> Bytes` (0 to 1 GiB), all from a cryptographically secure generator seeded by the operating system; there is no seed, a test fixes the values with `mock Random`. |
| **`std/path`** | `path::join(parts)`, `clean`, `dir`, `base`, `ext`, `is_abs`, `relative(base, target) -> Result<String, Error>` and `matches(pattern, path)` work on paths with `/` between their parts, as text, without looking at the disk: `join` leaves out empty parts and cleans, `clean` gives the shortest path to the same place (`"."` for an empty one), `ext` is the ending from the last `.` (`".gz"`), `relative` is `Invalid` between an absolute and a relative path, and in a pattern `*` and `?` stand for characters other than `/` and `[a-z]`/`[^a-z]` for one of a set (`Fs.walk(dir)` and `matches` together find files). | — |
| **`std/regex`** | `regex::parse(pattern) -> Result<Regex, Error>` reads a pattern once (RE2 syntax without Unicode tables: no back references or look-around, matching in time linear in the text; `\d`, `\w`, `\s`, `\b` and `(?i)` are ASCII only; Unicode classes `\p{...}` and class intersection, difference and nesting are not patterns; a bad pattern is `Invalid` and says what is wrong, and a bad literal pattern is a compile error); `regex::is_match(re, text)`, `find(re, text) -> Match?`, `find_all(re, text, limit)`, `replace(re, text, with, limit)` (`$1`, `\${name}`, `$$` in `with`) and `split(re, text, limit)` take it; a `Match` has `text`, `start`, `end` in characters and its groups by number (`groups: Map<Int, Group>`) and name (`named: Map<String, Group>`); `regex::escape(text)` makes text a pattern that matches itself. | — |
| **`std/html`** | `html::escape(text)` writes `&`, `<`, `>`, `"` and `'` as entities, the text an `<Html>` literal gives for interpolated text, for HTML built outside one; `html::unescape(text)` replaces every named (`&eacute;`) and numbered (`&#x1F600;`) character reference ended by `;` and leaves anything else as it is. | — |
| **`std/xml`** | `xml::decode<T>(text) -> Result<T, Error>` reads the root element into `T` (a field is the attribute of its name or else the child element of its name, every such child for a `List`, a field named `text` the element's text; numbers, `Bool`, `Decimal`, dates and unit enums from text; a misfit is `Invalid` and names the field) and `xml::encode(value, root)` writes each field as a child element; `xml::parse(text) -> Result<XmlElement, Error>` gives any document as a tree (`XmlElement { name, attributes, children: List<XmlNode> }`, `enum XmlNode { Element(XmlElement), Text(String) }`, names as written, comments left out) and `xml::build(root)` writes one back escaped. A `<!DOCTYPE ...>`, an entity other than the five of XML and numbered references, and nesting deeper than 512 are `Invalid`, with the line. | — |
| **`std/template`** | `template::parse(text) -> Result<Template, Error>` reads a logic-less template once (`{{name}}`, `{{a.b}}`, `{{.}}`; `{{#name}}...{{/name}}` once per element of a `List` with the element in scope, once for `true` or a present optional; `{{^name}}...{{/name}}` for `false`, `None` and an empty `List`; `{{! comment }}`; a section tag or comment alone on its line takes the line); a section not closed or closed by another name, a tag not closed, and `{{{x}}}`, `{{&x}}`, partials and delimiter changes are `Invalid` with the line and column. `template::render_text(t, data) -> Result<String, Error>` writes the values of a struct or `Map` (names looked up from the value in scope outward) as they are; `template::render_html(t, data) -> Result<Html, Error>` escapes each value for where it stands, between tags and in a quoted attribute value byte for byte as an `<Html>` literal, at the start of a URL attribute with the literal's scheme check, an `Html` value between tags as it is. A missing name, a placeholder naming a struct, `Map` or `List`, a section over another type, and in HTML a placeholder inside `<script>`, `<style>`, a comment, an `on...` or `style` attribute, an unquoted attribute, a tag or the scheme of a URL, and a section ending elsewhere in the HTML than it starts, are `Invalid`. | — |
| **`std/net`** | `net::parse_ip(text) -> Result<IpAddress, Error>` (`text` written the short way, `version` 4 or 6, the 4 or 16 `bytes`, `is_loopback`, `is_private` for `10/8`, `172.16/12`, `192.168/16` and `fc00::/7`, `is_link_local`, `is_multicast`, `is_unspecified`, `zone` for the interface an IPv6 address names after `%`, as in `fe80::1%eth0`, `None` without one), `net::parse_prefix(text) -> Result<IpPrefix, Error>` (`text`, `address` with only its network bits, `bits`) and `net::contains(prefix, address) -> Bool` (`false` across versions); text that is no address or prefix is `Invalid`. | `!Net`: `Net.lookup(host) -> Result<List<IpAddress>, Error>` (system resolver, unknown name `NotFound`), DNS records from the system's name servers, a name without them `NotFound`: `Net.lookup_mail(domain) -> Result<List<MailServer>, Error>` (`MailServer { host, preference }`, lowest preference first), `Net.lookup_text(domain) -> Result<List<String>, Error>`, `Net.lookup_service(service, protocol, domain) -> Result<List<ServiceServer>, Error>` (`ServiceServer { host, port, priority, weight }` of `_service._protocol.domain`, by priority, then highest weight), `Net.lookup_canonical(host) -> Result<String, Error>` (where its aliases end, `host` when it is none), `Net.lookup_name_servers(domain) -> Result<List<String>, Error>` and `Net.lookup_names(address: IpAddress) -> Result<List<String>, Error>` (reverse); `Net.connect(address, timeout_ms = 30000, tls: Tls? = None) -> Result<Connection, Error>` (`Connection { id, address }`; with `tls`, the `Tls` record of `std/http` (`min_version` included), the handshake runs first and the certificate is checked against the host of `address`), `Net.write(connection, data, timeout_ms)`, `Net.read(connection, max = 65536, timeout_ms) -> Result<Bytes, Error>` (empty once closed), `Net.close(connection)` (a closed connection is `Invalid` afterwards); servers are handlers the runtime runs, never a loop of the program: `Net.listen(address, tls: ServerTls? = None) -> Result<Listener, Error>` (`Listener { id, address }` with the port chosen for port 0; an address in use is `Conflict`, one not of this machine `Invalid`; `ServerTls { certificate, key }` is PEM text), `Net.serve_tcp(listener, handle: fn(Connection) -> Result<(), Error>, limit = 64) -> Result<(), Error>` (`handle` runs for every accepted connection, at most `limit` at once on tasks as `concurrent_each` runs them, and the connection is closed when it returns; an `Err` or runtime error of `handle` is logged like one of a handler of `Http.serve` and the server goes on; returns `Ok(())` on Ctrl-C or SIGTERM after the running handlers, or once `Net.close_listener(listener)` closed it; the signal stops the servers of `Http.serve` too, and a second signal, or one while no server runs, ends the program); UDP: `Net.exchange_datagram(address, data, timeout_ms = 5000) -> Result<Bytes, Error>` (one datagram and its answer), `Net.bind(address) -> Result<DatagramSocket, Error>` (`DatagramSocket { id, address }`), `Net.send_datagram(socket, address, data)`, `Net.receive_datagram(socket, timeout_ms = 5000) -> Result<Datagram?, Error>` (`Datagram { from, data }`, `None` when none came in time), `Net.serve_udp(socket, handle: fn(Datagram) -> Bytes?, limit = 64)` (sends back what `handle` answers, nothing for `None`; stops as `serve_tcp` does) and `Net.close_socket(socket)`; a timeout is `Err` with the message `timeout`. |
| **`std/mail`** | `mail::parse_address(text) -> Result<Address, Error>` (`Address { name = "", email }`), `mail::parse_address_list(text)` (a quoted name may hold a comma), `mail::format_address(address) -> String` (the name quoted where needed) and `mail::parse_message(text) -> Result<Received, Error>` (`headers: Map<String, List<String>>` under lowercase names, folded values unfolded, every value of a repeated header; `body` as it came); no address, or a header line without `:`, is `Invalid`. | `!Mail`: `Mail.send(server: SmtpServer, message: Message) -> Result<(), Error>` over SMTP (`SmtpServer { host, port = 587, security: Security = StartTls, user, password, timeout_ms = 30000, tls: Tls = Tls {} }`, `Security::StartTls`/`Tls` check the server with `tls`, the `Tls` record of `std/http` (built-in roots unless `root_certificates`, client certificate, `min_version`; PEM without a certificate or key is `Invalid`), `Plain` is for test servers and uses no `tls`; login with PLAIN or LOGIN when `user` is given; `Message { from, to, cc, bcc, reply_to, subject, text, html, attachments: List<Attachment> }` is built as text, HTML or both with the attachments after them, `bcc` not named in it); an address that is none is `Invalid`, a refused or unreachable server `Internal`. |
| **`std/state`** | — | `!State`: values kept by name for as long as the program runs (under `rsc dev`, until a changed file restarts it), shared by every request of `Http.serve` and every `concurrent` task, each name holding one type: `State.get<T>(name) -> T?`, `State.set(name, value)`, `State.update(name, initial, change: fn(T) -> T) -> T` (stores and answers `change(old)`, `initial` when nothing is stored; no other `update` or `set` of the name runs in between, so a counter counts every request) and `State.get_or_init(name, init: fn() -> T) -> T` (`init` runs once; callers that come while it runs wait). Reading a name as another type stops the program ("`State` holds `100` under `"hits"`, but this call expects `String`"); `update` or `get_or_init` inside the function of another, or `set` of the name being changed, stops it too, which rules out waiting forever. A `test` reaches it only through `mock State`. There is no lock and no channel: shared changes go through `update`. |
| **`std/image`** | `image::decode(data, max_pixels = 40000000) -> Result<Image, Error>` reads the first frame of a PNG, JPEG or GIF into `Image { width, height, pixels: Bytes }` (RGBA, four bytes a pixel, rows from the top left); the size comes from the header first, so a picture of more than `max_pixels` is `Invalid` before it is unpacked, as are other bytes; `image::format_of(data) -> ImageFormat?` (`Png`, `Jpeg`, `Gif`) checks the first bytes; `image::encode(image, format = ImageFormat::Png, quality = 90) -> Result<Bytes, Error>` (`quality` 1–100 for JPEG, which drops alpha; `pixels` not `width * height * 4` bytes long are `Invalid`); pure `image::new(width, height, fill = transparent)`, `pixel(image, x, y) -> Color` (`Color { red, green, blue, alpha = 255 }`), `set_pixel`, `crop(image, x, y, width, height)`, `resize(image, width, height)` (Catmull-Rom) and `draw(onto, image, x, y)` (alpha-blended, clipped) answer new images; coordinates outside the image fail their `requires`, and a new or scaled image holds at most 40 million pixels. | — |
| **`std/encoding`** | `encoding::parse_csv(text, separator = ",") -> Result<List<List<String>>, Error>` reads CSV (RFC 4180: quoted fields hold separators, `""` and line breaks; every row as long as the first, else `Invalid`) and `encoding::build_csv(rows, separator = ",")` writes it, quoting only where needed; `encoding::build_table(rows, gap = 2, align_right = [])` writes rows in columns as wide as their widest cell (in characters), padding the columns in `align_right` on the left; `encoding::parse_pem(text) -> Result<List<PemBlock>, Error>` reads every `-----BEGIN label-----` block (`label`, `headers`, `data: Bytes`) and `encoding::build_pem(blocks)` writes them; `encoding::parse_der(data) -> Result<DerValue, Error>` reads one ASN.1 value in DER into a tree (`Integer(Int)` or, past an `Int`, `BigInteger(Bytes)`; `BitString { data, length }` in bits; `OctetString`, `Null`, `Boolean`, `ObjectIdentifier` as dotted text, `Utf8String`/`PrintableString`/`Ia5String`, `UtcTime`/`GeneralizedTime` as `DateTime`, `Sequence`/`Set` of children, context-specific `Tagged { number, children }` and `TaggedBytes { number, data }`, `Raw` for any other element) and `encoding::build_der(value) -> Result<Bytes, Error>` writes it back byte for byte; BER-only forms, cut-off data, nesting past 64, trailing bytes and values DER cannot hold (a `BigInteger` that fits an `Int`, a `UtcTime` outside 1950–2049) are `Invalid`. | — |
| **`std/errors`** | `errors::has_kind(error, kind) -> Bool` is whether `error` or any error in its chain of causes has `kind`; `errors::root(error) -> Error` is the last error of the chain, the one without a cause (`error` itself when it has none). The cause is the field `cause` of `Error`, wrapped with `Error { message: "load config", kind: error.kind, cause: Some(error) }`. An error holds one cause: errors of several tasks stay a `List<Error>`. | — |

#### Official Leafs

What few programs need, or what needs large Rust crates, is not a standard module but an official leaf in `leafs/` of the repository: a package with a `contract.rsx` and a native library that `rsc` builds with `cargo` the first time a project uses it, so `rsc` itself stays small. An app depends on one by path (`archive = { path = "…/leafs/archive" }`) and imports it like any package; its `Error` is the standard one, and `ErrorKind` comes from `use std/errors::{ErrorKind}`.

| Leaf | Functions (no effect) | Capability (effect) |
| :--- | :--- | :--- |
| **`crypto_pki`** (`leafs/crypto-pki/`) | After `use crypto_pki::{Pki, Hash, …}` (the `Hash` of the leaf; `std/crypto` has SHA-256, SHA-384 and SHA-512 only), on `Bytes`: `crypto_pki::hash(data, algorithm = Hash::Sha256)` and `crypto_pki::hmac(key, message, algorithm = Hash::Sha256)` with `Hash::Md5`, `Sha1`, `Sha224`, `Sha256`, `Sha384`, `Sha512`, `Sha3_224`, `Sha3_256`, `Sha3_384`, `Sha3_512`; `crypto_pki::shake(data, length, strength = 256)` (SHAKE128/256, up to 1 GiB); `crypto_pki::checksum(data, algorithm = Checksum::Crc32) -> Int` (`Crc32`, `Crc32c`, `Crc64Iso`, `Crc64Ecma`, `Adler32`, `Fnv32`, `Fnv32a`, `Fnv64`, `Fnv64a`; a 64-bit one as its bit pattern); `crypto_pki::hkdf(secret, salt, info, length, algorithm = Hash::Sha256) -> Result<Bytes, Error>` (RFC 5869, `Invalid` past 255 digests) and `crypto_pki::pbkdf2(password, salt, iterations, length, algorithm = Hash::Sha256)`; `crypto_pki::open(key, sealed, associated = empty, cipher = Cipher::AesGcm) -> Result<Bytes, Error>` (`AesGcm` with a 16-, 24- or 32-byte key, `ChaCha20Poly1305` with 32); keys as values `PrivateKey { kind: KeyKind, der: Bytes }` (PKCS#8) and `PublicKey { kind, der }` (SubjectPublicKeyInfo), `KeyKind::Ed25519`, `X25519`, `P256`, `P384`, `Rsa`: `crypto_pki::parse_private_key(der)` (PKCS#8, SEC1 or PKCS#1), `parse_public_key(der)` (SubjectPublicKeyInfo or PKCS#1), `public_key(key)`, `verify(key, message, signature, hash = Hash::Sha256, padding = RsaPadding::Pss) -> Bool` (`hash` and `padding` for RSA only), `decrypt(key, ciphertext, hash = Hash::Sha256) -> Result<Bytes, Error>` (RSA-OAEP) and `shared_secret(key, peer) -> Result<Bytes, Error>` (ECDH); `sign` gives an ECDSA signature as `r` and `s` side by side, `verify` also reads ASN.1 DER; `crypto_pki::parse_certificate(der) -> Result<Certificate, Error>` reads an X.509 certificate (`subject`, `issuer`, `serial`, `not_before`, `not_after`, `dns_names`, `email_addresses`, `ip_addresses`, `uris`, `is_ca`, `public_key: PublicKey?`, `der`) `crypto_pki::issued_by(certificate, issuer) -> Bool` checks one link of a chain (issuer name, CA, signature), and `crypto_pki::verify_chain(leaf, intermediates, roots, at: DateTime, host: String? = None, crls: List<Crl> = []) -> Result<(), Error>` a whole chain as a TLS client does (intermediates in any order, dates at `at`, CA constraints, a server certificate, `host` against the DNS and IP alternative names; roots as passed; a certificate of the chain whose serial one of `crls` lists, signed by that certificate's issuer, is revoked, whatever the CRL's dates, and without `crls` nothing is; a failure is `Invalid` and says what failed); `crypto_pki::system_roots() -> List<Certificate>` the root CAs Mozilla trusts for TLS servers, bundled with the leaf and the same on every system (the operating system's store is not read), to pass as `roots`; `crypto_pki::create_certificate(template: CertificateTemplate, key: PublicKey, signer: PrivateKey, issuer: Certificate? = None) -> Result<Certificate, Error>` makes an X.509 certificate (`CertificateTemplate { subject, serial, not_before, not_after, dns_names = [], email_addresses = [], ip_addresses = [], uris = [], is_ca = false, key_usages: List<KeyUsage> = [], extended_key_usages: List<ExtendedKeyUsage> = [] }`, `subject` as RFC 4514 text, `serial` in hex; `KeyUsage::DigitalSignature`, `ContentCommitment`, `KeyEncipherment`, `DataEncipherment`, `KeyAgreement`, `CertSign`, `CrlSign`; `ExtendedKeyUsage::ServerAuth`, `ClientAuth`, `CodeSigning`, `EmailProtection`, `TimeStamping`, `OcspSigning`), signed by `issuer`'s key `signer` or, without `issuer`, self-signed, and gives it as `parse_certificate` reads it; `crypto_pki::create_csr(subject, key: PrivateKey, dns_names = [], ip_addresses = [], email_addresses = [], uris = []) -> Result<CertificateRequest, Error>` and `crypto_pki::parse_csr(der) -> Result<CertificateRequest, Error>` make and read a PKCS #10 request (`subject`, the four name lists, `public_key: PublicKey?`, `der`; parsing checks its signature); both sign deterministically (Ed25519, ECDSA with the curve's hash, RSA PKCS #1 v1.5 with SHA-256), so they are plain functions, and a failure is `Invalid` (an X25519 key, a name, date or serial a certificate cannot hold, a signer that does not match); `crypto_pki::create_crl(revoked: List<RevokedCertificate>, number, this_update, next_update, signer, issuer: Certificate) -> Result<Crl, Error>` makes a certificate revocation list the same way (`Invalid` for an issuer that is no CA or lists key usages without `CrlSign`, and `next_update` not after `this_update`), `crypto_pki::parse_crl(der) -> Result<Crl, Error>` reads one (`Crl { issuer, number: String?, this_update, next_update: DateTime?, revoked: List<RevokedCertificate { serial, revoked_at }>, der }`) and `crypto_pki::crl_issued_by(crl, issuer) -> Bool` checks its issuer name, CA, `CrlSign` and signature (`false` for RSA-PSS, and such a CRL does not count in `verify_chain`); ML-KEM (FIPS 203): `MlKemKey { params: MlKem, seed: Bytes }` (`MlKem::MlKem768`, `MlKem1024`; the 64-byte seed), `crypto_pki::mlkem_encapsulation_key(key) -> Result<Bytes, Error>` (1184 or 1568 bytes) and `crypto_pki::mlkem_decapsulate(key, ciphertext) -> Result<Bytes, Error>` (32 bytes; a ciphertext of the right length not made for the key gives an unrelated key, implicit rejection; a seed or ciphertext of the wrong length is `Invalid`). | `!Pki`: `Pki.seal(key, plaintext, associated = empty, cipher = Cipher::AesGcm) -> Result<Bytes, Error>`, which draws a random 12-byte nonce and gives nonce, ciphertext and tag together; `Pki.generate_key(kind, bits = 2048) -> PrivateKey` (`bits` of an RSA key, 2048 to 16384), `Pki.sign(key, message, hash = Hash::Sha256, padding = RsaPadding::Pss) -> Result<Bytes, Error>` (Ed25519; ECDSA with SHA-256 on P-256, SHA-384 on P-384; RSA PSS or `Pkcs1v15`), `Pki.encrypt(key, message, hash = Hash::Sha256) -> Result<Bytes, Error>` (RSA-OAEP), `Pki.mlkem_generate(params = MlKem::MlKem768) -> MlKemKey` and `Pki.mlkem_encapsulate(encapsulation_key) -> Result<MlKemEncapsulation, Error>` (`shared_key`, `ciphertext`; the parameter set from the key's length, `Invalid` for another length or a key FIPS 203 rejects). |
| **`archive`** (`leafs/archive/`) | After `use archive::{Compression, Entry, Error}`:  `archive::compress(data, format = Compression::Gzip, level = 6) -> Bytes` and `archive::decompress(data, format = Compression::Gzip, limit = 1073741824) -> Result<Bytes, Error>` for gzip, zlib and raw deflate (`Compression::Gzip`, `Zlib`, `Deflate`; a level outside 0–9 is a compile error where it is a literal); `archive::read_zip(data, limit = 1073741824)`/`read_tar(data) -> Result<List<Entry>, Error>` and `archive::write_zip`/`write_tar(entries) -> Result<Bytes, Error>` with `Entry { name, data: Bytes }` (files only, in the archive's order; a `.tar.gz` is `read_tar(decompress(data)?)`). What is written carries a fixed time, so the same entries give the same bytes. Bytes of another format, more than `limit` bytes unpacked, and an entry name that is absolute or climbs out with `..` are `Invalid`. | — |

### Colorless Concurrency + `concurrent(...)`

No `async` or `await` keywords exist: a call that does I/O returns when it is done. When you want parallel fan-out, call `concurrent(...)`, which runs each call on its own OS thread:

```rust
use std/sql::{Sql}
pub struct DegreeRow { pub id: Int, pub code: String, pub years: Int }
pub struct DeptRow { pub id: Int, pub name: String }
fn load() !Sql {
    let (_, _) = concurrent(
        fn() !Sql { Sql.query<DegreeRow>("SELECT id, code, years FROM degree") },
        fn() !Sql { Sql.query<DeptRow>("SELECT id, name FROM department") },
    )
}
```

`concurrent_each(items, limit, work)` runs `work` for every element of a list, at most `limit` calls at a time, and is the list of the results in the order of the elements: a pool of workers, which RustScript writes without mutexes or channels. Its effects, mocks, shared `var`s and transactions behave as for `concurrent`; a limit below 1 is an error ("`concurrent_each` runs at least one call at a time"), at compile time for a literal.

### Built-in `test` & Deterministic `mock`

`rsc test` runs every `test` block of a file or folder; `rsc test --filter login` runs only those whose name contains `login` and counts the rest as filtered out. `rsc test --cover` (combinable with `--filter`) then prints, per source file of the project sorted by path, the share of its statements the tests ran and the lines of those that did not (`uncovered: 5-6, 14`), and a total; the standard modules, dependencies and the code of `test` blocks are not counted. `skip("reason")`, written only inside a `test`, ends a test that cannot run here: it is listed as `SKIP` with its reason, counted as skipped, and does not fail the run. `fuzz(seeds, check)`, also only inside a `test`, calls `check` with every seed of a `List<Bytes>` or `List<String>` (other input types are a compile error); `rsc test [path] --fuzz <text> [--fuzz-time 10s] [--fuzz-seed N]` takes the one test whose name contains the text and that calls `fuzz` (several or none is an error that lists them) and calls `check` with inputs changed at random from the seeds (bytes or characters replaced, inserted, deleted, repeated, spliced from another input; a `String` stays valid text) until the time is up (`ms`, `s`, `m`, `h`; 10 seconds by default) or a call fails by a failed `assert` or a runtime error (what `check` returns is ignored). The failing input is shrunk for up to two seconds and shown escaped with its length, beside the failure and its place; the run prints the seed of its random generator first, so `--fuzz-seed` repeats it. Only the first `fuzz` call of the test changes inputs; a later one runs its seeds. Mocks and effects inside `check` behave as in any closure of the test. Tests live right alongside application code and swap capabilities deterministically in memory without dependency-injection boilerplate:

```rust
use std/sql::{Sql, Error}
use std/text
fn count_degrees() -> Result<Int, Error> !Sql {
    let Some(n) = Sql.query_optional<Int>("SELECT COUNT(*) FROM degree")? else { return Ok(0) }
    Ok(n)
}
test "count_degrees returns mocked count" {
    let result = mock Sql {
        query_optional(sql, _params) => {
            assert(sql.contains("FROM degree"))
            Ok(Some(7))
        }
    } in {
        count_degrees()
    }

    assert_eq(result, Ok(7))
}
```

A `mock` replaces the whole capability: inside `mock Fs { ... } in { ... }`, a method of `Fs` that the `mock` does not list fails the test at the call (`` `Fs.write_text` is not mocked in this `mock Fs` ``), and nothing of `Fs` runs for real. An arm of a generic method is checked when the call runs against the type the call asks for: `Ok([1, 2])` for `Sql.query<Degree>(...)` fails the test at the call, naming `Result<List<Degree>, Error>`. `Sql.transaction(body)` is structure, not an effect: inside `mock Sql` it runs `body` directly against the arms, and a `transaction` arm is a compile error.

A handler shares the `var`s of the function the `mock` is written in: what it changes is seen by the next call, by the block after `in`, and after the `mock`, also when the calls come from `concurrent(...)` tasks. A test counts or records calls that way:

```rust
use std/sql::{Sql, Error}
fn purge() -> Result<(), Error> !Sql {
    Sql.execute("DELETE FROM a")?
    Sql.execute("DELETE FROM b")?
    Ok(())
}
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

---

## 6. Complete End-to-End Example: `degrees` + `degree_label`

Below is a complete, runnable single-module web service (`src/degrees.rsx`) demonstrating SQL queries, in-memory relational grouping, `<Html>` rendering, JSON negotiation, `!Sql` capabilities, and deterministic Leaf mocking:

```rust
use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/list
use std/text

// 1. Database Row Shapes & Domain API Types (Zero #[derive] needed)
pub struct DegreeRow {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
}

pub struct DegreeLabelRow {
    pub degree_id: Int,
    pub lang: String,
    pub label: String,
}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int,
    pub labels: Map<String, String>,
}

// 2. Native <Html> View Component
pub fn DegreeList(degrees: List<Degree>, lang: String) -> Html {
    <section class="degrees">
        <h1>"University Degrees"</h1>
        <ul class="grid">
            ${for d in degrees {
                let title = d.labels[lang] ?? d.labels["en"] ?? d.code
                <li data-id=${"${d.id}"}>
                    <strong>${title}</strong>
                    <span>"${d.code} · ${d.years} years"</span>
                </li>
            }}
        </ul>
    </section>
}

// 3. Data Access & In-Code Relational Join
fn load_all_degrees() -> Result<List<Degree>, Error> !Sql {
    let rows = Sql.query<DegreeRow>(
        """
        SELECT id, code, years
        FROM degree
        ORDER BY code ASC
        """,
    )?

    let label_rows = Sql.query<DegreeLabelRow>(
        """
        SELECT degree_id, lang, label
        FROM degree_label
        """,
    )?

    let by_degree = label_rows.group_by(fn(r) { r.degree_id })

    let degrees = for row in rows {
        var labels: Map<String, String> = {}
        for item in by_degree[row.id] ?? [] {
            labels[item.lang] = item.label
        }
        Degree {
            id: row.id,
            code: row.code,
            years: row.years,
            labels: labels,
        }
    }

    Ok(degrees)
}

fn load_degree_by_id(id: Int) -> Result<Degree?, Error> !Sql {
    let Some(row) = Sql.query_optional<DegreeRow>(
        "SELECT id, code, years FROM degree WHERE id = ?",
        [id],
    )? else {
        return Ok(None)
    }

    let label_rows = Sql.query<DegreeLabelRow>(
        "SELECT degree_id, lang, label FROM degree_label WHERE degree_id = ?",
        [id],
    )?

    var labels: Map<String, String> = {}
    for item in label_rows {
        labels[item.lang] = item.label
    }

    Ok(Some(Degree {
        id: row.id,
        code: row.code,
        years: row.years,
        labels: labels,
    }))
}

// 4. The Server: `main` serves every request with `routes` until Ctrl-C
pub fn main() -> Result<(), Error> !Sql, !Http {
    Http.serve(routes)
}

// 5. Honest HTTP Router (`Result<Response, Error> !Sql`)
pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["degrees"]) => {
            let degrees = load_all_degrees()?
            let lang = req.query["lang"] ?? "en"

            if req.accepts_html() {
                Ok(http::html(DegreeList(degrees, lang)))
            } else {
                Ok(http::json(degrees))
            }
        }

        (Method::Get, ["degrees", raw_id]) => {
            let Some(id) = Int.parse(raw_id) else {
                return Ok(http::bad_request("Invalid degree id: ${raw_id}"))
            }

            let Some(degree) = load_degree_by_id(id)? else {
                return Ok(http::not_found("Degree ${id} not found"))
            }

            Ok(http::json(degree))
        }

        _ => Ok(http::not_found("Not found")),
    }
}

// 6. Deterministic In-Memory Capability Test (`rsc test`)
test "GET /degrees joins multilingual labels and GET /degrees/:id handles 200/400/404" {
    mock Sql {
        query(sql, _params) => {
            if sql.contains("FROM degree_label") {
                Ok([
                    DegreeLabelRow { degree_id: 1, lang: "en", label: "Computer Science" },
                    DegreeLabelRow { degree_id: 1, lang: "ro", label: "Informatică" },
                ])
            } else {
                Ok([
                    DegreeRow { id: 1, code: "BSC-CS", years: 3 },
                ])
            }
        }
        query_optional(_sql, params) => {
            if params == [1] {
                Ok(Some(DegreeRow { id: 1, code: "BSC-CS", years: 3 }))
            } else {
                Ok(None)
            }
        }
    } in {
        let list_res = routes(Request.get("/degrees?lang=ro").with_header("Accept", "text/html"))?
        assert_eq(list_res.status, 200)
        assert(list_res.body_text().contains("Informatică"))

        let one_res = routes(Request.get("/degrees/1"))?
        assert_eq(one_res.status, 200)

        let missing = routes(Request.get("/degrees/999"))?
        assert_eq(missing.status, 404)

        let bad = routes(Request.get("/degrees/not-an-int"))?
        assert_eq(bad.status, 400)
    }
}
```

---

## 7. Ecosystem & Packages (`rsc.toml` & Dynamic Rust-Crate Leaf Plugins)

RustScript v0.2 introduces `rsc.toml` package management and dynamic Rust-crate leaf plugins:

- **`rsc.toml` Packages:**
  - A package is used by the name it has under `[dependencies]`: `use badge_pkg::{Formatter}` for its types, `badge_pkg::render_badge(...)` for its functions, `use badge_pkg/render` for one of its modules (see "Modules & Explicit `use`").
  - `kind = "pure"` guarantees zero ambient capabilities for business logic and packages.
  - `kind = "leaf"` wraps native Rust crates (via `rsc-leaf-sdk`) into compiled `.so` / `.dylib` plugins loaded in `<0.3ms`.
- **A Leaf Is a Package Whose Code Is a Rust Library.** Its contract says in RustScript what the library offers:

  <!-- ignore: a contract.rsx, where a function may have no body; that is valid only in the contract of a native leaf, which needs a project -->
  ```rust,ignore
  // slug_leaf/contract.rsx: the root module of the leaf
  pub fn slugify(title: String) -> String          // a plain function: pure

  pub capability Slug {                            // a capability: its methods have an effect
      fn unique(title: String) -> String !Slug
  }
  ```

  <!-- ignore: imports the native leaf slug_leaf, which needs a project with a manifest -->
  ```rust,ignore
  use slug_leaf::{Slug}

  pub fn url(title: String) -> String {
      "/posts/${slug_leaf::slugify(title)}"
  }

  pub fn new_url(title: String) -> String !Slug {
      "/posts/${Slug.unique(title)}"
  }
  ```

  - **A function declared outside a capability** has no body in the contract, is pure, and is called through the module like every other function of a package. It cannot have an effect (`!Slug`) or a type parameter, and a test does not `mock` it.
  - **A capability** carries the effects. A file that uses it imports it by name, like a type: in a call, in a `!Slug` and in a `mock`.
  - **Modules:** `contract.rsx` is the root module; a file `contract/history.rsx` is the module `history` (`use slug_leaf/history::{Entry}`, `history::count(...)`). A module may declare a capability of its own, so a leaf can have several, or none.
  - **`Error`** (`pub struct Error { pub message: String, pub kind: ErrorKind = ErrorKind::Internal, pub cause: Error? = None }`, with `pub enum ErrorKind { Invalid, NotFound, Conflict, Internal }`) is one type across leafs and standard modules; `cause` is the error this one was caused by, `None` unless a literal gives it (`Error { message: "load config", kind: error.kind, cause: Some(error) }`), and `"${error}"` writes the messages of the chain from the outside in, joined by `": "` (`load config: file missing`), while a list, an `Err(...)` and a failed `assert_eq` show an error with every field; `json::encode` writes `cause` as an object or `null`; `std/errors` walks the chain; `ErrorKind` is imported by name like `Error`. A `json::decode` error is `Invalid`, a duplicate unique key of `Sql` is `Conflict`, a missing path of `Fs` is `NotFound` and one already there `Conflict`; the modules name their other `Invalid` errors on their own rows, and every other error of a standard module or a leaf is `Internal`. A leaf contract writes `pub struct Error { pub message: String }` and gets the standard one. A module that imports a standard module returning it (`std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`, `std/proc`, `std/url`, `std/encoding`, `std/path`, `std/regex`, `std/xml`, `std/net`, `std/mail`, `std/image`, `std/template`, `std/errors`) and declares its own `Error` is a compile error whose help says to rename the own type (`AppError`); so is a project whose root module declares one while another module imports such a module or a leaf returns it.
  - **The library** exports its side with `rsc_leaf_sdk::export_leaf! { functions: ..., capabilities: ... }`, whose handlers take and give `serde_json::Value`, or with `value_functions` and `value_capabilities`, whose handlers take and give `LeafValue`, which holds `Bytes` as they are. `[leaf]` in `rsc.toml` is optional.
  - **The wire:** a value crosses into the library in the shape of its JSON (a struct an object, an enum without data the name of its variant, `Decimal`, `DateTime` and the like as text, `None` as null), written in a binary format: a tag byte per value, little-endian numbers, an `Int` as a zigzag varint, `String` and `Bytes` as a varint length and the raw bytes, a list or an object as a varint count and its elements. The arguments are one list; a reply is the value, or an error with its kind and message. A library built with the current `rsc-leaf-sdk` says so by exporting `rsc_leaf_wire` and `rsc_leaf_invoke_wire`; one without them is called with UTF-8 JSON through `rsc_leaf_invoke`, unchanged.
- **CLI Commands:**
  - `rsc init` — Initialize a new `rsc.toml` project.
  - `rsc add <dependency>` — Add packages or leaf plugins.
  - `rsc fix` — Automatically apply typecheck / capability Quick Fixes.
