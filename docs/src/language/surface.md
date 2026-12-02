# The Language Surface

<!-- Generated from crates/conformance/surface.txt and surface_overlaps.txt. Do not edit: change those files and run `UPDATE_SURFACE=1 cargo test -p rsc-conformance --test surface`. -->

Everything a program can write without an import, with what each entry is for. The list is checked against the compiler in both directions, so it is complete: a name or a form that is not here is not part of the core language. Standard modules, leafs and capabilities are described on their own pages.

## Declarations

| Written | What it is for |
| :--- | :--- |
| `use billing::{Invoice}` | make a module, and the types it names, usable in this file |
| `struct Point { x: Int, y: Int = 0 }` | a record type with named fields |
| `enum Shape { Dot, Circle(Float) }` | a type that is one of several named variants |
| `interface Shape { fn area(self) -> Float; }` | a set of methods several types can provide |
| `impl Point { ... }`, `impl Shape for Circle { ... }` | the methods of a type, or how it provides an interface |
| `capability Mailer { fn send(to: String) }` | a named group of calls into the outside world, tracked as `!Mailer` |
| `fn add(a: Int, b: Int = 1) -> Int { a + b }` | a function |
| `pub fn slugify(title: String) -> String` | a function a native leaf provides, declared in its contract only |
| `test "adds" { ... }` | a test next to the code it checks |
| `Dot` | a variant without data |
| `Circle(Float)` | a variant with positional data |
| `Rect { w: Float, h: Float }` | a variant with named data |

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
| `{ let x = 1; x + 1 }` | several statements with the value of the last expression |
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
| `Some(x)`, `Shape::Circle(r)`, `Rect { w, h }` | match one variant and name its data |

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
| `String` | a text |
| `Bytes` | raw bytes |
| `DateTime` | a point in time |
| `Html` | escaped HTML built with `<tag>` |
| `Json` | a JSON value of unknown shape |
| `List<T>` | an ordered list |
| `Map<K, V>` | keys with values, in insertion order |
| `Result<T, E>` | a value (`Ok`) or an error (`Err`) |
| `SqlParam` | a value passed to an SQL statement |

## Operators

| Written | What it is for |
| :--- | :--- |
| `a + b` | add numbers, join texts |
| `a - b` | subtract |
| `a * b` | multiply |
| `a / b` | divide |
| `a % b` | remainder |
| `a == b` | equal |
| `a != b` | not equal |
| `a < b` | less than |
| `a <= b` | less than or equal |
| `a > b` | greater than |
| `a >= b` | greater than or equal |
| `a && b` | both |
| `a \|\| b` | at least one |
| `a ?? b` | the value of an optional, or a fallback when it is `None` |
| `-x` | negate a number |
| `!done` | negate a truth value |
| `x = y` | set |
| `x += y` | add to |
| `x -= y` | subtract from |
| `x *= y` | multiply by |
| `x /= y` | divide by |

## Built-in values and functions

| Written | What it is for |
| :--- | :--- |
| `None` | the missing value of an optional |
| `Some(x)` | a present value of an optional |
| `Ok(x)` | the success of a `Result` |
| `Err(e)` | the failure of a `Result` |
| `print(x)` | write to standard output |
| `println(x)` | write to standard output, followed by a line break |
| `assert(done)` | fail the test or the program when a condition is false |
| `assert_eq(found, expected)` | fail, showing both values, when two values differ |
| `concurrent(a(), b())` | run several calls at the same time and get all their results |

## Methods of every value

| Written | What it is for |
| :--- | :--- |
| `x.clone()` | the value itself; values are copied anyway |

## Int, Float, Decimal

| Written | What it is for |
| :--- | :--- |
| `n.abs()` | the number without its sign |
| `Int.parse(text)` | read a whole number from a text, as an optional |
| `Int.from_decimal(d)` | a decimal as a whole number, fraction cut off |
| `Int.from_float(f)` | a float as a whole number, fraction cut off |
| `f.ceil()` | the next whole number upwards, as an `Int` |
| `f.floor()` | the next whole number downwards, as an `Int` |
| `f.round()` | the nearest whole number, as an `Int` |
| `Float.parse(text)` | read a float from a text, as an optional |
| `Float.from_int(n)` | a whole number as a float |
| `Float.from_decimal(d)` | a decimal as a float |
| `d.round(2)` | the decimal with exactly that many fractional digits |
| `Decimal.parse(text)` | read a decimal from a text, as an optional |
| `Decimal.from_int(n)` | a whole number as a decimal |

## String

| Written | What it is for |
| :--- | :--- |
| `text.len()` | the number of characters |
| `text.is_empty()` | whether it has no characters |
| `text.chars()` | its characters as a list of one-character texts |
| `text.contains(part)` | whether a text occurs in it |
| `text.starts_with(part)` | whether it begins with a text |
| `text.ends_with(part)` | whether it ends with a text |
| `text.replace(from, to)` | the text with every occurrence replaced |
| `text.split(",")` | the pieces between a separator |
| `text.to_lower()` | the text in lower case |
| `text.to_upper()` | the text in upper case |
| `text.trim()` | the text without white space at both ends |

## Bytes, DateTime, Html

| Written | What it is for |
| :--- | :--- |
| `data.len()` | the number of bytes |
| `data.to_utf8()` | the bytes as a text |
| `Bytes.from_utf8(text)` | a text as bytes |
| `at.to_iso()` | the time as ISO 8601 text |
| `at.unix()` | the time as seconds since 1970 |
| `DateTime.from_unix(seconds)` | the time of a count of seconds since 1970 |
| `DateTime.parse(text)` | read a time from ISO 8601 text, as an optional |
| `view.render()` | the HTML as a text |

## List

| Written | What it is for |
| :--- | :--- |
| `items.len()` | the number of elements |
| `items.is_empty()` | whether it has no elements |
| `items.contains(x)` | whether a value is one of the elements |
| `items.push(x)` | add an element at the end of a `var` list |
| `items.pop()` | take the last element off a `var` list |
| `items.map(fn(x) { ... })` | a list with every element changed |
| `items.filter(fn(x) { ... })` | the elements a condition holds for |
| `items.find(fn(x) { ... })` | the first element a condition holds for, as an optional |
| `items.any(fn(x) { ... })` | whether a condition holds for at least one element |
| `items.all(fn(x) { ... })` | whether a condition holds for every element |
| `items.fold(0, fn(sum, x) { sum + x })` | one value built up over all elements |
| `prices.sum()` | the sum of a list of numbers |
| `names.join(", ")` | a list of texts as one text |
| `items.sort_by(fn(a, b) { a.n - b.n })` | the list in the order a comparison gives |
| `items.sort_by_key(fn(x) { x.name })` | the list in the order of one value per element |
| `items.group_by(fn(x) { x.kind })` | a map from a key to the elements that have it |

## Map

| Written | What it is for |
| :--- | :--- |
| `totals.len()` | the number of keys |
| `totals.is_empty()` | whether it has no keys |
| `totals.contains_key(k)` | whether a key is present |
| `totals.remove(k)` | take a key and its value out of a `var` map |
| `totals.keys()` | the keys as a list |
| `totals.values()` | the values as a list |

## Reserved words

| Written | What it is for |
| :--- | :--- |
| `pub` | make a declaration visible outside its module |
| `fn` | starts a function, a closure or a function type |
| `struct` | starts a struct |
| `enum` | starts an enum |
| `interface` | starts an interface |
| `impl` | starts the methods of a type |
| `capability` | starts a capability |
| `use` | starts an import |
| `let` | starts a binding that does not change |
| `var` | starts a binding that may change |
| `if` | starts a choice by a condition |
| `else` | starts the other branch of `if` or `let` |
| `for` | starts a loop |
| `in` | separates the binding of a loop, or the arms of a `mock`, from what follows |
| `continue` | goes to the next element |
| `break` | leaves the loop |
| `return` | leaves the function |
| `match` | starts a choice by the shape of a value |
| `test` | starts a test |
| `mock` | starts the replacement of a capability |
| `true` | the truth value |
| `false` | the other truth value |
| `self` | the receiver of a method |
| `mut self` | marks a method that changes its receiver |

## Overlaps

RustScript aims at one way to do a thing. These are the places where there are two today: an entry above whose job another form also does, or one entry with two spellings. Each is listed until it is removed or kept on purpose.

### Two spellings of exactly the same thing

| One way | The other way | Note |
| :--- | :--- | :--- |
| `fn save() -> () { }` | `fn save() { }` | open |
| `!Clock, Log` | `!Clock, !Log` | open; the formatter writes the first, the docs teach the second |
| `use std/http::Response` | `use std/http::{Response}` | open; the formatter writes the first, the docs teach the second |
| two `use` lines for one standard module | one line that names both | open; an error for the modules of a project |
| `use std/json;` | `use std/json` | open; the formatter removes the semicolon |
| fields separated by line breaks | fields separated by commas | open; the formatter writes commas |
| variants separated by line breaks | variants separated by commas | open; the formatter writes commas |
| `capability Store` | `capability Store {}` | open; the formatter writes the braces |
| `Open()` | `Open` | open |
| `(Int)` | `Int` | open; the formatter removes the parentheses |
| `fn(Int)` | `fn(Int) -> ()` | open; the formatter writes `-> ()` |
| `save(x);` | `save(x)` | open; the formatter removes the semicolon |
| `return total` as the last line | `total` as the last line | open |
| `Point(1, 2)`, `Point(x: 1, y: 2)` | `Point { x: 1, y: 2 }` | open |
| `Point { x: 9, ...base }` | `Point { ...base, x: 9 }` | open; the formatter puts the spread first |
| `area(w: 2, h: 3)`, `area(h: 3, w: 2)` | `area(2, 3)` | open |
| `box.pick::<Int>(2)` | `box.pick<Int>(2)` | open; the formatter removes the `::` |
| `if (n > 1) { ... }` | `if n > 1 { ... }` | open; the formatter removes the parentheses |
| arms without commas | arms with commas | open; the formatter writes commas |
| `[1, 2,]`, `add(a, b,)` | `[1, 2]`, `add(a, b)` | open; the formatter removes the trailing comma |
| `1_000`, `007` | `1000`, `7` | open; the formatter writes plain digits |
| `1.50` | `1.5` | open; the formatter removes the zero |
| `"a\nb"` | a `"""` block with a line break | open; the formatter writes the block |
| `"\$5"` | `"$5"` | open; the formatter removes the backslash |
| `mock Sql { ... }, Log { ... } in { ... }` | one `mock` inside the other | open |
| `class=${"x"}`, `${"hi"}`, `<br></br>`, `disabled=${true}` | `class="x"`, `"hi"`, `<br />`, `disabled` | open; the formatter rewrites the first and the third |
| `done == false`, `done == true` | `!done`, `done` | open |
| `println(count)` | `println("${count}")` | open |
| `Open` in a pattern | `Status::Open` | open; outside a pattern only the second is accepted |
| `Some(unused)` | `Some(_)` | open |
| `[first, ...]` | `[first, ..]` | open; the formatter writes two dots |

### Accepted and ignored

| One way | The other way | Note |
| :--- | :--- | :--- |
| `x.clone()` | `x` | open |
| `pub` on a field | the field without it | open; fields are visible everywhere |
| `pub` on a method, type arguments on the type (`impl<T> Box<T>`) | without them | open |
| `pub` and `;` on a method | without them | open; the formatter removes both |
| `!Store` on a method of `capability Store` | without it | open; every method of a capability has its effect |
| an effect in the signature that the body does not use | without it | open |
| the braces of a `use` line for a standard module | `use std/http` alone | open; its types are usable either way |
| `var` for a binding that is never changed | `let` | open |
| `return` or `()` as the last line of a function without a result | nothing | open |
| `else { }` | no `else` | open; the formatter removes it |
| a type parameter on an arm, more or fewer parameters than the method has | the parameters of the method | open |
| `Point { x, .. }` | `Point { x }` | open; a struct pattern need not name every field |

### A short form of one case of a more general form

| One way | The other way | Note |
| :--- | :--- | :--- |
| `text.is_empty()` | `text.len() == 0` | open |
| `items.is_empty()` | `items.len() == 0` | open |
| `totals.is_empty()` | `totals.len() == 0` | open |
| `totals.contains_key(k)` | `totals[k] != None` | open |
| `items.contains(value)` | `items.any(fn(x) { x == value })` | open |
| `prices.sum()` | `prices.fold(0, fn(sum, x) { sum + x })` | open |
| `items.any(fn(x) { ... })` | `items.find(fn(x) { ... }) != None` | open |
| `items.all(fn(x) { ... })` | `!items.any(fn(x) { !... })` | open |
| `items.sort_by_key(fn(x) { x.n })` | `items.sort_by(fn(a, b) { a.n - b.n })` | open; only for a number as the key, a text key has no other way |
| `totals.keys()` | `for (key, _) in totals { key }` | open |
| `totals.values()` | `for (_, value) in totals { value }` | open |
| `Decimal.from_int(1)` for a number written in the program | `1d` | open |
| `x += y` | `x = x + y` | open |
| `x -= y` | `x = x - y` | open |
| `x *= y` | `x = x * y` | open |
| `x /= y` | `x = x / y` | open |
| `println(x)` | `print("${x}\n")` | open |
| `assert_eq(found, expected)` | `assert(found == expected)` | open; `assert_eq` shows both values when it fails, `assert` cannot |
| a default value for a parameter, `area(2)` | every argument written out, `area(2, 3)` | open |
| `let x = 1` | `let x: Int = 1` | open; the type is needed where it cannot be found out, as for `[]` and `{}` |
| `pick(2)` | `pick<Int>(2)` | open; the type is needed where it cannot be found out |
| `Point { x, y }` | `Point { x: x, y: y }` | open; the formatter writes the long form |
| `Box { v: 1 }` | `Box<Int> { v: 1 }` | open |
| `fn(x) { x + 1 }` | `fn(x: Int) -> Int { x + 1 }` | open |
| `items.map(double)` | `items.map(fn(x) { double(x) })` | open |
| `else if done { ... }` | `else { if done { ... } }` | open |
| `user?.name` | `match user { Some(u) => Some(u.name), None => None }` | open |
| `load()?.name` on a `Result` | `(load()?).name` | open; the formatter writes the first |
| `Point { x }` | `Point { x: x }` | open |
| `found ?? fallback` | `match found { Some(x) => x, None => fallback }` | kept: the one way to give an optional a fallback |
| `load()?` | `match load() { Ok(x) => x, Err(e) => return Err(e) }` | kept: the one way to pass an error on |
| `let Some(x) = found else { return 0 }` | `match found { Some(x) => ..., None => return 0 }` | kept: the one way to unwrap and leave early |

### Two general features that can each do the job

| One way | The other way | Note |
| :--- | :--- | :--- |
| `for x in items { if x < 0 { continue } x * 10 }` | `items.filter(fn(x) { x >= 0 }).map(fn(x) { x * 10 })` | open |
| `items.fold(0, fn(sum, x) { sum + x })` | a `for` loop that changes a `var` | open |
| `if done { a } else { b }` | `match done { true => a, false => b }`, and `match n { x if x > 5 => a, _ => b }` for `if n > 5` | open |
| `point.label()` | a function that takes the value, `label(point)` | open; an interface needs methods |
| `fn main() -> Int { 7 }`, whose result is printed | `println(7)` in `main` | open |
| `a + b` on two texts | `"${a}${b}"` | open |
| `items + [x]` | `items.push(x)` on a `var` | open |
| `println("a", 1, true)` with several arguments | `println("a ${1} ${true}")` | open |
| `found != None` | `match found { Some(_) => true, None => false }` | kept: the one way to ask whether an optional has a value |
| `point.x = 2` | `point = Point { ...point, x: 2 }` | open |
| `let Point { x, .. } = point` | `point.x` | open |
