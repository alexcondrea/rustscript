# Lists, Maps & Texts (`std/list`, `std/map`, `std/text`)

The base language gives a list `len`, `push` and `pop`, a map `len` and `remove`, and a text `len`. Everything else you can ask them comes from three standard modules. A module adds **methods** to a built-in type, and a file has them only when it says `use` for the module. A call reads like any method call:

```rust
use std/list
use std/text

pub fn main() {
    let names = ["  ada ", "grace", " alan"]
    let shouted = for name in names {
        name.trim().to_upper()
    }
    println("${shouted.join(", ")} ${shouted.is_empty()}")
}
```

Without `use std/text`, `name.trim()` is the ordinary error `type `String` has no method `trim``, and its help says where the method comes from: `` `trim` comes from `std/text`: add `use std/text` ``.

The modules hold no types and no capability, so nothing goes into the braces of the `use` line, and a call has no effect (no `!`, nothing to mock).

## `std/list`

| Method | Result |
| :--- | :--- |
| `items.all(fn(x) { ... })` | `Bool`: the condition holds for every element |
| `items.any(fn(x) { ... })` | `Bool`: it holds for at least one element |
| `sorted.binary_search(x)` | `(Int, Bool)`: on a list sorted in natural order, the position of `x`, or where it would be put in, and whether it is there |
| `items.chunk(size)` | `List<List<T>>`: the elements in lists of `size`, the last one shorter when they do not divide evenly; it `requires size >= 1` |
| `items.contains(x)` | `Bool`: `x` is one of the elements |
| `items.dedupe()` | the list without elements equal to the one before them; on a sorted list, every element once |
| `items.find(fn(x) { ... })` | `T?`: the first element the condition holds for |
| `items.fold(init, fn(acc, x) { ... })` | the value built up over all elements, starting with `init` |
| `items.group_by(fn(x) { ... })` | `Map<K, List<T>>`: the elements by the key the function returns |
| `queue.heap_push(x, fn(x) { key })`, `queue.heap_pop(fn(x) { key })` | the list as a priority queue: `queue[0]` is the element with the smallest key, `heap_push` adds one and `heap_pop` takes the first off; both take time in proportion to the logarithm of the length when written as `queue = queue.heap_push(...)` (or `s.queue = s.queue.heap_push(...)` for a field); every call on one queue gives the same key function |
| `items.index_of(x)` | `Int?`: the position of the first element equal to `x` |
| `items.is_empty()` | `Bool` |
| `items.is_sorted()` | `Bool`: every element is less than or equal to the next |
| `texts.join(sep)` | `String`: a `List<String>` as one text; declared as `impl List<String>` |
| `items.min()`, `items.max()` | `T?`: the smallest or greatest element in natural order, `None` for an empty list |
| `items.reverse()` | the list from its last element to its first |
| `items.slice(start, end)` | the elements from `start` up to, not including, `end` (default: the end of the list); an `end` past the end stops there; it `requires start >= 0` and `end >= start` |
| `items.sort_by(fn(a, b) { ... })` | the list in the order a comparison gives: an `Int`, negative when `a` comes first; elements the comparison calls equal keep their order |
| `items.sort_by_key(fn(x) { ... })` | the list in the order of one value per element, elements with the same key in their order; a `Float` key that is `NaN` comes after every number |
| `numbers.sum()` | the sum of a `List<Int>`, `List<Float>` or `List<Decimal>`, with the same element type; declared as one `impl` per type |

## `std/map`

| Method | Result |
| :--- | :--- |
| `totals.contains_key(k)` | `Bool` |
| `totals.is_empty()` | `Bool` |
| `totals.keys()` | `List<K>`, in insertion order |
| `totals.merge(other)` | `Map<K, V>`: the entries of `totals` with those of `other` added; a key in both gets the value of `other` |
| `totals.values()` | `List<V>`, in insertion order |

`binary_search`, `is_sorted`, `min` and `max` need `T: Ordered`, `contains`, `dedupe` and `index_of` need `T: Equatable`.

Every method returns a new value. Putting elements in and taking them out is cutting and joining: `items.slice(0, i) + [x] + items.slice(i)` puts `x` in at `i`, `items.slice(0, i) + items.slice(i + 1)` takes the element at `i` out, and `[x] + items` and `items.slice(1)` work at the front; each of these copies the list, so a queue taken from the front in a loop is better walked by position (`for i in 0..limit { let Some(job) = jobs[i] else { break } ... }`) or kept as a heap. The natural order is `items.sort_by_key(fn(x) { x })`. The entries of a map as a list of pairs are `for pair in totals { pair }`.

```rust
use std/list

struct Job {
    name: String,
    priority: Int,
}

pub fn main() {
    var queue: List<Job> = []
    for job in [Job { name: "deploy", priority: 2 }, Job { name: "fix", priority: 1 }] {
        queue = queue.heap_push(job, fn(j) { j.priority })
    }
    let Some(next) = queue[0] else { return }
    queue = queue.heap_pop(fn(j) { j.priority })
    println("${next.name} ${queue.len()} ${[3, 1, 2].max()} ${[1, 3, 5].binary_search(3)}")
}
```

## `std/text`

Positions, lengths and widths count characters (Unicode scalar values), as `text.len()` does. The number of bytes of a text in UTF-8 is `Bytes.from_utf8(text).len()`, and `data.is_utf8()` says whether bytes from outside are UTF-8 that `data.to_utf8()` reads without replacing anything.

| Method | Result |
| :--- | :--- |
| `text.capitalize()` | the text with its first character in upper case |
| `text.chars()` | `List<String>`: one one-character text per character |
| `text.code_points()` | `List<Int>`: the Unicode code point of each character; `String.from_code_points(points)` makes the text again |
| `text.contains(part)` | `Bool` |
| `text.count(part)` | `Int`: how often `part` occurs, without overlaps; it `requires part != ""` |
| `text.ends_with(end)` | `Bool` |
| `text.equals_ignore_case(other)` | `Bool`: the texts are equal once both are in lower case |
| `text.index_of(part)` | `Int?`: the position of the first occurrence, `None` when there is none |
| `text.is_empty()` | `Bool` |
| `text.is_letter()`, `text.is_digit()`, `text.is_whitespace()`, `text.is_upper()`, `text.is_lower()`, `text.is_punctuation()` | `Bool`: the text has characters and each is a letter, a decimal digit of any script, white space, an upper case or a lower case letter, or punctuation, as Unicode classifies it; ask one character with `c.is_digit()` inside `for c in text.chars()` |
| `text.last_index_of(part)` | `Int?`: the position of the last occurrence |
| `text.lines()` | `List<String>`: the lines, each without its `\n` or `\r\n`; a line break at the end starts no empty line, so a file read whole is taken line by line with `for line in text.lines()` |
| `text.pad_start(width, fill)`, `text.pad_end(width, fill)` | the text filled up to `width` characters at the start or the end with `fill` (default `" "`, one character); a text already that wide is returned as it is |
| `text.quote()` | the text as a string literal, in quotes and with escapes, as interpolation shows a text inside a list |
| `text.repeat(count)` | the text `count` times; it `requires count >= 0` |
| `text.replace(from, to, limit)` | the text with the first `limit` occurrences of `from` replaced (default: all); it `requires from != ""` like `split` (to put text between the characters, write `text.chars().join(to)`) |
| `text.slice(start, end)` | the characters from `start` up to, not including, `end` (default: the end of the text); an `end` past the end stops there; it `requires start >= 0` and `end >= start` |
| `text.split(sep, limit)` | `List<String>`: the pieces between the separator, at most `limit` of them (default: all), the last holding the rest; it `requires sep != ""`, so `text.split("")` is a compile error and an empty separator that only shows up at run time stops the call (the characters of a text are `text.chars()`) |
| `text.split_once(sep)` | `(String, String)?`: the text before and after the first separator, `None` when there is none |
| `text.starts_with(start)` | `Bool` |
| `text.to_lower()`, `text.to_upper()` | the text in lower or upper case |
| `text.trim(chars)`, `text.trim_start(chars)`, `text.trim_end(chars)` | the text without the listed characters at both ends, the start or the end; `chars` defaults to white space |
| `text.trim_prefix(prefix)`, `text.trim_suffix(suffix)` | the text without that start or end once, or as it is when it has none |
| `literal.unquote()` | `String?`: the text a string literal stands for, `None` when it is not one; `text.quote().unquote()` is `Some(text)` |
| `text.words()` | `List<String>`: the pieces between runs of white space, none of them empty |

```rust
use std/text

pub fn main() {
    let line = "  total=19.99  "
    let Some((key, value)) = line.trim().split_once("=") else { return }
    println("${key.pad_end(8, ".")}${value.pad_start(8)}")
}
```

A value is shaped for a column or a log line by methods, inside the interpolation:

```rust
use std/text

pub fn main() {
    let code = "  A-17 "
    let ok = code.trim().split("-").len() == 2 && code.trim().slice(2).is_digit()
    println("${code.trim().quote()} ${ok} #${255.to_base(16).pad_start(4, "0")} ${(2.0 / 3.0).to_fixed(2)}")
}
```

## Rules

- **The import decides:** a file has the methods of a module when it has a `use` line for it, written with or without braces. Two modules that add the same method to the same type clash at the call, and the error names both.
- **The base wins:** a module cannot declare a method the base keeps (`len`, `push`, `pop`, `remove`): that is an error at the declaration.
- **Your own modules do the same:** see [Methods that a Module Adds to a Type](../language/modules.md#methods-that-a-module-adds-to-a-type).
