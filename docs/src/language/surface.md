# The Language Surface

<!-- Generated from crates/conformance/surface.txt. Do not edit: change that file and run `UPDATE_SURFACE=1 cargo test -p rsc-conformance --test surface`. -->

Everything a program can write without an import, with what each entry is for. The list is checked against the compiler in both directions: its keywords, the nodes of its syntax tree with their fields, and the built-in names it accepts. Standard modules, leafs and capabilities are described on their own pages.

## Declarations

| Written | What it is for |
| :--- | :--- |
| `use billing::{Invoice}` | make a module, and the types it names, usable in this file |
| `struct Point { x: Int, y: Int = 0 }` | a record type with named fields; a field without `pub` is read, written and built only inside its module |
| `enum Shape { Dot, Circle(Float) }` | a type that is one of several named variants |
| `interface Shape { fn area(self) -> Float; }` | a set of methods several types can provide |
| `impl Point { ... }`, `impl Shape for Circle { ... }`, `impl String { pub fn shout(self) -> String { ... } }` | the methods of a type, or how it provides an interface; a method without `pub` is called only inside its module, and a method of an interface impl is as visible as the interface; on a built-in type a module adds methods that only files importing the module have |
| `capability Mailer { fn send(to: String) }` | a named group of calls into the outside world, tracked as `!Mailer` |
| `const MAX: Int = 10`, `pub const LIMITS: List<Int> = [1, 2]` | a name for a value known when the program is compiled (literals, operators, other `const`s, list, map, tuple, struct and enum literals); used by its name in its module and as `module::MAX` from another, if `pub` |
| `fn add(a: Int, b: Int = 1) -> Int { a + b }` | a function |
| `pub fn slugify(title: String) -> String` | a function a native leaf provides, declared in its contract only |
| `test "adds" { ... }` | a test next to the code it checks |
| `Dot` | a variant without data |
| `Circle(Float)` | a variant with positional data |
| `Rect { w: Float, h: Float }` | a variant with named data |

## Parts of a declaration or a call

| Written | What it is for |
| :--- | :--- |
| `fn first<T>(items: List<T>) -> T?`, `struct Box<T> { value: T }` | a function or a type that works for any type put in its place |
| `fn max<T: Ordered>(a: T, b: T) -> T`, `fn has<T: Equatable>(items: List<T>, x: T) -> Bool`, `impl<T: Ordered> Box { ... }` | what a type parameter must support: `Equatable` for `==`, `!=` and lookups by equality, `Ordered` (which includes `Equatable`) for `<`, `>`, `<=`, `>=` and sorting; a type parameter without a bound supports neither |
| `fn area(self) -> Float` | the value a method is called on |
| `-> Int` | the type of what a function gives back; without it, nothing |
| `fn load() -> Int !Sql` | the capabilities a function uses, which its callers must name too |
| `fn page(size: Int) -> Int requires size > 0 else "a page holds at least one item"` | what the arguments of a call must satisfy; a call with constant arguments (literals, or a `let` of a constant) that break it is an error, any other call is checked when it runs |
| `fn area(w: Int, h: Int = 1)` | the value of a parameter when a call leaves it out; it comes after every parameter without one, and an argument is passed by position, and it cannot read another parameter |
| `y: Int = 0` | the value of a field when a struct value leaves it out |
| `Some(n) if n > 5 => "many"` | a further condition on a pattern that can fail; a failing guard goes on with the next arm |
| `fn double(n: Int) -> Int { n * 2 }` | the last expression of a block is its value |

## Statements

| Written | What it is for |
| :--- | :--- |
| `let x = 1`, `let Some(x) = found else { return 0 }` | bind a value that does not change; with `else`, leave when the pattern does not match |
| `var count = 0` | bind a value that later statements may change |
| `count = 5`, `point.x = 2`, `totals[key] = 1` | change a `var`, one of its fields or one of its elements |
| `log(x)` | evaluate an expression for what it does |

## Expressions

| Written | What it is for |
| :--- | :--- |
| `()` | the value of "nothing" |
| `42` | a whole number |
| `3.14` | a floating-point number |
| `19.99d` | an exact decimal number |
| `true`, `false` | a truth value |
| `"text"`, `"""several lines"""` | a text |
| `"total: ${sum}"` | a text with values put into it |
| `self` | the value a method was called on |
| `count` | the value of a name |
| `Shape::Dot`, `billing::total` | a variant of an enum, or a function of a module |
| `(a, b)` | several values as one |
| `[1, 2, 3]` | a list |
| `{"a": 1}` | a map |
| `Point { x: 1 }`, `Point { ...base, x: 1 }` | a struct value, optionally copied from another with fields replaced |
| `-x`, `!done` | a value with a prefix operator |
| `a + b`, `a == b`, `a ?? b` | two values with an operator between them |
| `0..n` | the whole numbers from the start up to, not including, the end |
| `point.x`, `user?.name` | a field of a value; with `?.`, `None` when the value is `None` |
| `items[0]`, `totals[key]` | an element of a list or a map, as an optional |
| `add(1, 2)` | call a function |
| `items.len()`, `user?.label()` | call a method of a value |
| `load()?` | take the `Ok` value, or return the `Err` from this function |
| `{ let x = 1` and `x + 1 }` on the next line, then `}` | several statements with the value of the last expression |
| `if x > 0 { 1 } else { 2 }` | choose between two branches by a condition |
| `for item in items { ... }` | run a body once per element; as an expression, the list of the body's values |
| `match shape { Shape::Dot => 0.0, Shape::Circle(r) => r }` | choose a branch by the shape of a value, with every case covered |
| `fn(x) { x + 1 }` | a function as a value |
| `mock Sql { query(sql, params) => Ok([]) } in { ... }` | replace a capability for a block, in tests |
| `<p class="x">${name}</p>` | an escaped piece of HTML |
| `return x` | leave the function with a value |
| `break` | leave the loop |
| `continue` | go to the next element of the loop |

## Patterns

| Written | What it is for |
| :--- | :--- |
| `_` | match anything and name nothing |
| `x` | match anything and name it |
| `0`, `"GET"` | match one value |
| `(a, b)` | match each part of a tuple |
| `[first, second]`, `[first, ..]` | match a list by its elements |
| `Some(x)`, `Shape::Circle(r)`, `Shape::Rect { w, h }` | match one variant and name its data |

## Types

| Written | What it is for |
| :--- | :--- |
| `()` | the type of "nothing" |
| `Int`, `List<Int>`, `Invoice` | a built-in or declared type |
| `Int?` | a value or `None` |
| `(Int, String)` | several types as one |
| `fn(Int) -> Int` | the type of a function value |
| `Bool` | true or false |
| `Int` | a whole number (64 bit) |
| `Float` | a floating-point number |
| `Decimal` | an exact decimal number, for money |
| `BigInt` | a whole number of any size, beyond the 64 bits of an `Int` |
| `String` | a text |
| `Bytes` | raw bytes |
| `DateTime` | a point in time (UTC, to the nanosecond) |
| `Date` | a day of the calendar, without a time of day or zone |
| `Duration` | a span of time, to the nanosecond (about 292 years either way) |
| `Zone` | a named IANA time zone, for wall clock parts and layouts |
| `Html` | escaped HTML built with `<tag>` |
| `Json` | a JSON value of unknown shape; a type of `std/json`, imported with `use std/json::{Json}` |
| `List<T>` | an ordered list |
| `Map<K, V>` | keys with values, in insertion order |
| `Result<T, E>` | a value (`Ok`) or an error (`Err`) |
| `SqlParam` | a value passed to an SQL statement |

## Operators

| Written | What it is for |
| :--- | :--- |
| `a + b` | add numbers, join lists or bytes |
| `a - b` | subtract |
| `a * b` | multiply |
| `a / b` | divide |
| `a % b` | remainder, with the sign of the left operand; exact for a `Decimal` |
| `a == b` | equal |
| `a != b` | not equal |
| `a < b` | less than |
| `a <= b` | less than or equal |
| `a > b` | greater than |
| `a >= b` | greater than or equal |
| `a && b` | both |
| `a \|\| b` | at least one |
| `a ?? b` | the value of an optional, or a fallback when it is `None` |
| `a & b` | the bits set in both `Int`s |
| `a \| b` | the bits set in at least one `Int` |
| `a ^ b` | the bits set in exactly one `Int` (exclusive or, not a power) |
| `n << count` | the bits of an `Int` moved to the left, zeros coming in; a count of 64 or more gives `0`, a negative one is an error |
| `n >> count` | the bits of an `Int` moved to the right, the sign bit coming in; a count of 64 or more gives `0` or `-1`, a negative one is an error |
| `-x` | negate a number |
| `!done`, `!bits` | negate a truth value; flip every bit of an `Int` |
| `x = y` | set |
| `x += y` | add to |
| `x -= y` | subtract from |
| `x *= y` | multiply by |
| `x /= y` | divide by |
| `x &= y` | keep only the bits also set in `y` |
| `x \|= y` | set the bits of `y` too |
| `x ^= y` | flip the bits set in `y` |
| `x <<= n` | move the bits to the left |
| `x >>= n` | move the bits to the right |

## Built-in values and functions

| Written | What it is for |
| :--- | :--- |
| `None` | the missing value of an optional |
| `Some(x)` | a present value of an optional |
| `Ok(x)` | the success of a `Result` |
| `Err(e)` | the failure of a `Result` |
| `print(text)` | write a `String` to standard output |
| `println(text)` | write a `String` to standard output, followed by a line break |
| `assert(done)` | fail the test or the program when a condition is false |
| `assert_eq(found, expected)` | fail, showing both values, when two values differ |
| `skip("needs a network")` | end a test that cannot run here; it is reported as skipped, not failed |
| `fuzz(["seed"], fn(text) { ... })` | call a check with every seed (`Bytes` or `String`); `rsc test --fuzz <name>` also tries inputs changed from them until one fails |
| `concurrent(a(), b())` | run several calls at the same time and get all their results |
| `concurrent_each(items, 4, fn(item) { ... })` | call a function for every element, at most that many calls at a time, and get the results in the order of the elements |

## Methods of every value

| Written | What it is for |
| :--- | :--- |

## Int, Float, Decimal, BigInt, Bool

| Written | What it is for |
| :--- | :--- |
| `n.abs()` | the number without its sign |
| `n.min(m)` | the smaller of two numbers |
| `n.max(m)` | the greater of two numbers |
| `n.compare(m)` | `-1`, `0` or `1` as the first number is smaller, equal or greater: what `sort_by` takes |
| `n.to_base(16)` | the number as text in a base from 2 to 36, letters in lower case |
| `n.wrapping_add(m)` | the sum on the 64 bits, wrapping around instead of stopping on overflow, for hashes and checksums |
| `n.wrapping_sub(m)` | the difference on the 64 bits, wrapping around instead of stopping on overflow |
| `n.wrapping_mul(m)` | the product on the 64 bits, wrapping around instead of stopping on overflow |
| `Int.parse(text, base)` | read a whole number from a text, in a base from 2 to 36 (default 10), as an optional |
| `Int.from_decimal(d)` | a decimal as a whole number, fraction cut off |
| `Int.from_float(f)` | a float as a whole number, fraction cut off |
| `f.abs()` | the number without its sign, as a float |
| `f.min(g)` | the smaller of two numbers; a `NaN` counts as greater than every number, as when sorting |
| `f.max(g)` | the greater of two numbers; a `NaN` counts as greater than every number, as when sorting |
| `f.compare(g)` | `-1`, `0` or `1` as the first number is smaller, equal or greater; a `NaN` counts as greater than every number, as when sorting |
| `f.ceil()` | the next whole number upwards, as an `Int` |
| `f.floor()` | the next whole number downwards, as an `Int` |
| `f.round()` | the nearest whole number, as an `Int` |
| `f.to_fixed(2)` | the number as text with that many fractional digits, from 0 to 100, rounded half to even on its exact value |
| `f.to_exponential(2)` | the number as text in exponent form, such as `1.23e4`, with that many fractional digits |
| `Float.parse(text)` | read a float from a text, as an optional |
| `Float.from_int(n)` | a whole number as a float |
| `Float.from_decimal(d)` | a decimal as a float |
| `d.abs()` | the number without its sign, as a decimal; the one value that cannot be negated is a run-time error |
| `d.min(e)` | the smaller of two decimals |
| `d.max(e)` | the greater of two decimals |
| `d.compare(e)` | `-1`, `0` or `1` as the first decimal is smaller, equal or greater |
| `d.ceil()` | the next whole number upwards, as an `Int`; one that does not fit is a run-time error |
| `d.floor()` | the next whole number downwards, as an `Int`; one that does not fit is a run-time error |
| `d.round(2)` | the decimal with exactly that many fractional digits |
| `Decimal.parse(text)` | read a decimal from a text, as an optional |
| `Decimal.from_int(n)` | a whole number as a decimal |
| `b.min(c)` | the smaller of two big whole numbers |
| `b.max(c)` | the greater of two big whole numbers |
| `b.compare(c)` | `-1`, `0` or `1` as the first number is smaller, equal or greater |
| `BigInt.parse(text, base)` | read a whole number of any size from a text, in a base from 2 to 36 (default 10), as an optional |
| `BigInt.from_int(n)` | an `Int` as a `BigInt` |
| `Bool.parse(text)` | read `true` or `false` from a text, as an optional |

## String

| Written | What it is for |
| :--- | :--- |
| `text.len()` | the number of characters |
| `text.min(other)` | the text that sorts first, by code points |
| `text.max(other)` | the text that sorts last, by code points |
| `text.compare(other)` | `-1`, `0` or `1` as the text sorts before, with or after the other, by code points |
| `String.from_code_points(points)` | the text of a list of Unicode code points, `None` when one is not a Unicode scalar value |

## Bytes, DateTime, Html

| Written | What it is for |
| :--- | :--- |
| `data.contains(part)` | whether `part` occurs in the bytes |
| `data.ends_with(part)` | whether the bytes end with `part` |
| `data.index_of(part)` | the byte position where `part` first occurs, as `Int?` |
| `data.is_utf8()` | whether the bytes are valid UTF-8, which `to_utf8` reads without replacing anything |
| `data.last_index_of(part)` | the byte position where `part` last occurs, as `Int?` |
| `data.len()` | the number of bytes |
| `data.read_int(offset, 4)`, `data.read_int(0, 2, true)` | the signed number in `size` bytes (1, 2, 4 or 8) at `offset`, big-endian unless `little_endian`; `None` when the bytes are not there |
| `data.read_uint(offset, 2)` | the unsigned number in `size` bytes at `offset`; `None` when the bytes are not there or an 8-byte one is larger than the largest `Int` |
| `data.read_uvarint(offset)` | the unsigned varint at `offset` and the number of bytes it takes, as `(Int, Int)?` |
| `data.read_varint(offset)` | the signed (zigzag) varint at `offset` and the number of bytes it takes, as `(Int, Int)?` |
| `data.slice(start, end)`, `data.slice(start)` | the bytes from position `start` up to, not including, `end` (to the end when left out); positions past the end stop there |
| `data.split(separator)` | the pieces between each occurrence of `separator`, which is one or more bytes, as `List<Bytes>` |
| `data.starts_with(part)` | whether the bytes start with `part` |
| `data.to_base32()`, `data.to_base32(false)` | the bytes in base32 (RFC 4648), padded with `=` unless `padded` is `false` |
| `data.to_base32_hex()` | the bytes in base32 with the extended hex alphabet (`0-9A-V`), padded unless `padded` is `false` |
| `data.to_base64()`, `data.to_base64(false)` | the bytes in base64 (RFC 4648), padded with `=` unless `padded` is `false` |
| `data.to_base64_url(false)` | the bytes in base64 with the URL and file name alphabet (`-` and `_`), padded unless `padded` is `false` |
| `data.to_hex()` | the bytes as lowercase hexadecimal, two digits each |
| `body.to_quoted_printable()` | the bytes in quoted-printable (RFC 2045) for mail: printable ASCII stays, other bytes are `=XX`, line breaks are `\r\n` and lines longer than 76 are broken with `=` |
| `data.to_utf8()` | the bytes as a text |
| `Bytes.from_base32(text) ?? fallback` | the bytes a base32 text holds, padded or not; `None` for a text base32 cannot write |
| `Bytes.from_base32_hex(text)` | the bytes a base32 text with the extended hex alphabet holds; `None` if it is not one |
| `Bytes.from_base64(text) ?? fallback` | the bytes a base64 text holds, padded or not; `None` for a text base64 cannot write |
| `Bytes.from_base64_url(token)` | the bytes a base64 text with the URL alphabet holds, padded or not; `None` if it is not one |
| `Bytes.from_hex(text)` | the bytes hexadecimal digits hold, two per byte, either case; `None` for anything else |
| `Bytes.from_int(n, 4)`, `Bytes.from_int(n, 2, true)` | `n` in `size` bytes (1, 2, 4 or 8), big-endian unless `little_endian`; a number that fits neither the signed nor the unsigned range of that size is a runtime error |
| `Bytes.from_quoted_printable(text)` | the bytes a quoted-printable text holds, broken lines joined; `None` for a `=` without two hex digits |
| `Bytes.from_utf8(text)` | a text as bytes |
| `Bytes.from_uvarint(n)` | `n`, 0 or more, as an unsigned varint: 7 bits a byte, the high bit set on every byte but the last |
| `Bytes.from_varint(n)` | `n` as a signed varint, zigzag-encoded so that small negative numbers stay short |
| `at.to_iso()` | the time as ISO 8601 text |
| `at.unix()` | the time as seconds since 1970 |
| `DateTime.from_unix(seconds)` | the time of a count of seconds since 1970 |
| `DateTime.parse(text, layout, zone)` | read a time from RFC 3339 text (`Z` or an offset such as `+02:00`, converted to UTC), or with a layout, a text without an offset read as wall clock time of the zone (default UTC), as an optional |
| `at.hour(zone)` | the hour on the wall clock of the zone (default UTC) |
| `at.minute(zone)` | the minute on the wall clock of the zone (default UTC) |
| `at.second(zone)` | the second on the wall clock of the zone (default UTC) |
| `at.nanosecond()` | the nanoseconds within the second |
| `at.date(zone)` | the calendar day in the zone (default UTC) |
| `at.add_years(count, zone)` | the same wall clock time years later in the zone; a day the month lacks carries over |
| `at.add_months(count, zone)` | the same wall clock time months later in the zone; a day the month lacks carries over |
| `at.add_days(count, zone)` | the same wall clock time days later in the zone, across summer time changes |
| `at.truncate(unit)` | the time rounded down to a multiple of a `Duration` |
| `at.round(unit)` | the time rounded to the nearest multiple of a `Duration` |
| `at.min(other)` | the earlier of two times |
| `at.max(other)` | the later of two times |
| `at.compare(other)` | `-1`, `0` or `1` as the time is earlier, the same or later |
| `at.format(layout, zone)` | the time as text in a `%Y-%m-%d` layout, on the wall clock of the zone (default UTC) |
| `Date.parse(text, layout)` | read a date from `YYYY-MM-DD` or a layout, as an optional |
| `Date.from_parts(year, month, day)` | the date of a year, month and day, `None` when it does not exist |
| `day.year()` | the year |
| `day.month()` | the month, 1 to 12 |
| `day.day()` | the day of the month, 1 to 31 |
| `day.weekday()` | the day of the week, Monday 1 to Sunday 7 |
| `day.year_day()` | the day of the year, 1 to 366 |
| `day.iso_week()` | the ISO 8601 week-numbering year and week, as `(year, week)` |
| `day.add_years(count)` | the date years later; a day the month lacks carries over (Feb 29 + 1 year is Mar 1) |
| `day.add_months(count)` | the date months later; a day the month lacks carries over (Jan 31 + 1 month is Mar 2 or 3) |
| `day.add_days(count)` | the date days later |
| `day.days_until(other)` | the number of days from one date to another |
| `day.min(other)` | the earlier of two dates |
| `day.max(other)` | the later of two dates |
| `day.compare(other)` | `-1`, `0` or `1` as the date is earlier, the same or later |
| `day.at(hour, minute, second, zone)` | the time at which the wall clock of the zone (default UTC) shows that time on the day |
| `day.format(layout)` | the date as text in a `%d.%m.%Y` layout |
| `Duration.hours(count)` | a duration of whole hours |
| `Duration.minutes(count)` | a duration of whole minutes |
| `Duration.seconds(count)` | a duration of whole seconds |
| `Duration.ms(count)` | a duration of whole milliseconds |
| `Duration.micros(count)` | a duration of whole microseconds |
| `Duration.nanos(count)` | a duration of whole nanoseconds |
| `Duration.parse(text)` | read a duration such as `1h30m`, `1.5s` or `-250ms`, as an optional |
| `span.hours()` | the duration in whole hours, cut toward zero |
| `span.minutes()` | the duration in whole minutes, cut toward zero |
| `span.seconds()` | the duration in whole seconds, cut toward zero |
| `span.ms()` | the duration in whole milliseconds, cut toward zero |
| `span.micros()` | the duration in whole microseconds, cut toward zero |
| `span.nanos()` | the duration in nanoseconds |
| `span.abs()` | the duration without its sign |
| `span.min(other)` | the shorter of two durations |
| `span.max(other)` | the longer of two durations |
| `span.compare(other)` | `-1`, `0` or `1` as the duration is shorter, the same or longer |
| `span.truncate(unit)` | the duration cut toward zero to a multiple of a unit |
| `span.round(unit)` | the duration rounded to the nearest multiple of a unit, halves away from zero |
| `Zone.named(name)` | the IANA time zone of a name such as `Europe/Berlin`, `None` when there is none |
| `Zone.utc()` | the zone UTC, which every zone parameter defaults to |
| `zone.offset(at)` | how far the wall clock of the zone is ahead of UTC at a time |
| `view.render()` | the HTML as a text |

## List

| Written | What it is for |
| :--- | :--- |
| `items.len()` | the number of elements |
| `items.push(x)` | add an element at the end of a `var` list |
| `items.pop()` | take the last element off a `var` list |

## Map

| Written | What it is for |
| :--- | :--- |
| `totals.len()` | the number of keys |
| `totals.remove(k)` | take a key and its value out of a `var` map |

## Comments

| Written | What it is for |
| :--- | :--- |
| `// note` | a note to the end of the line |
| `/* note */` | a note between two marks |

## Reserved words

| Written | What it is for |
| :--- | :--- |
| `pub` | make a declaration, a field or a method visible outside its module |
| `fn` | starts a function, a closure or a function type |
| `struct` | starts a struct |
| `enum` | starts an enum |
| `interface` | starts an interface |
| `impl` | starts the methods of a type |
| `capability` | starts a capability |
| `const` | starts a constant |
| `use` | starts an import |
| `let` | starts a binding that does not change |
| `var` | starts a binding that may change |
| `if` | starts a choice by a condition |
| `else` | starts the other branch of `if` or `let`, or the message of `requires` |
| `for` | starts a loop |
| `in` | separates the binding of a loop, or the arms of a `mock`, from what follows |
| `continue` | goes to the next element |
| `break` | leaves the loop |
| `return` | leaves the function |
| `match` | starts a choice by the shape of a value |
| `test` | starts a test |
| `mock` | starts the replacement of a capability |
| `requires` | starts a condition on the arguments of a function, after its signature |
| `true` | the truth value |
| `false` | the other truth value |
| `self` | the receiver of a method |
| `mut self` | marks a method that changes its receiver |
