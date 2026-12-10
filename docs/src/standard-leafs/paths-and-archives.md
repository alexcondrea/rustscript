# Paths & Archives

Paths taken apart and put together, as text. Nothing here touches the disk: reading and writing files is `Fs` (see [System Leafs](system-leafs.md)), so nothing here needs a `mock`.

## `std/path`

<!-- ignore: the contract of std/path, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/path::{Error}

// Paths with `/` between their parts, taken apart and put together as
// text: nothing here looks at the disk.

// The parts with `/` between them, cleaned; empty parts are left out.
pub fn join(parts: List<String>) -> String
// The shortest path to the same place: one `/` between parts, no `.`
// parts, a `..` only at the start of a relative path; `"."` for an empty
// one.
pub fn clean(path: String) -> String
// Everything but the last part, cleaned: `"a/b"` for `"a/b/c.txt"`, `"."`
// for a path without a `/`.
pub fn dir(path: String) -> String
// The last part: `"c.txt"` for `"a/b/c.txt"`; `"/"` for `"/"`, `"."` for
// an empty path.
pub fn base(path: String) -> String
// The ending of the last part from its last `.`: `".txt"` for
// `"a/b/c.txt"`, `""` when it has none.
pub fn ext(path: String) -> String
pub fn is_abs(path: String) -> Bool
// The path from `base` to `target`, so that `join([base, it])` is
// `target`; `Invalid` when one is absolute and the other is not, or
// `base` climbs out with `..` further than `target` does.
pub fn relative(base: String, target: String) -> Result<String, Error>
// Whether the whole of `path` matches `pattern`: `*` is any run of
// characters other than `/`, `?` one such character, `[a-z]` and `[^0-9]`
// one character in or not in the set, and `\` takes the next character
// as it is. A `[` without its `]` is a runtime error.
pub fn matches(pattern: String, path: String) -> Bool
```

- **One separator, `/`.** A path is cut and joined at `/` on every system; a program reads and writes paths in that form, as URLs, archives and most tools do.
- **Cleaning is lexical**: `path::clean("a/b/../c")` is `"a/c"` whether or not `b` is a link. A path is not looked up, so `..` at the start of a relative path stays.
- **A file in a tree is found with `Fs.walk` and `path::matches`**: `walk` gives every path below a folder, `matches` keeps those of a pattern. A `*` never crosses a `/`, so `"*/*.rsx"` is one level down.

```rust
use std/fs::{Fs, Error}
use std/path

fn sources(dir: String) -> Result<List<String>, Error> !Fs {
    var found: List<String> = []
    for file in Fs.walk(dir)? {
        if path::matches("*.rsx", path::base(file)) {
            found.push(path::join([dir, file]))
        }
    }
    Ok(found)
}

fn main() -> Result<(), Error> !Fs {
    let dir = Fs.create_temp_dir()?
    Fs.write_text(path::join([dir, "main.rsx"]), "fn main() {}")?
    println("${sources(dir)?.len()} ${path::ext("report.tar.gz")} ${path::relative("/srv/app", "/srv/data")?}")
    Fs.remove(dir)
}
```
