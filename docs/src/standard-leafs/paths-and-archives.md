# Paths & Archives

Paths taken apart and put together as text, and bytes compressed and packed into archives as values. Nothing here touches the disk: reading and writing files is `Fs` (see [System Leafs](system-leafs.md)), so nothing here needs a `mock`.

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

## The leaf `archive`

Compression and archives are not a standard module: they are the official leaf `archive` in `leafs/archive/` of the repository, a package with a native library that `rsc` builds the first time a project uses it. An app depends on it by path and imports it like any other package:

```toml
[dependencies]
archive = { path = "../rustscript/leafs/archive" }
```

<!-- ignore: the contract of the leaf archive, which a single file cannot depend on -->
```rust,ignore
use archive::{Compression, Entry, Error}

// How `compress` packs bytes: gzip (`.gz`, RFC 1952), zlib (RFC 1950) or
// raw deflate (RFC 1951).
pub enum Compression {
    Gzip,
    Zlib,
    Deflate,
}

// A file in a zip or tar archive: its path inside the archive, parts
// joined with `/`, and its bytes.
pub struct Entry {
    pub name: String,
    pub data: Bytes,
}

// `level` runs from 0 (stored, fastest) to 9 (smallest).
pub fn compress(data: Bytes, format: Compression = Compression::Gzip, level: Int = 6) -> Bytes
    requires level >= 0 && level <= 9 else "the level runs from 0 (fastest) to 9 (smallest)"
// `Invalid` for bytes `format` did not write, or when they unpack to more
// than `limit` bytes.
pub fn decompress(data: Bytes, format: Compression = Compression::Gzip, limit: Int = 1073741824) -> Result<Bytes, Error>
    requires limit >= 0 else "`limit` is the most bytes to unpack, 0 or more"
// The files of a zip archive, in its order; folders are left out.
// `Invalid` for bytes that are no zip archive, an entry whose name is
// absolute or climbs out with `..`, or files of more than `limit` bytes
// together.
pub fn read_zip(data: Bytes, limit: Int = 1073741824) -> Result<List<Entry>, Error>
    requires limit >= 0 else "`limit` is the most bytes to unpack, 0 or more"
// A zip archive of the entries, each compressed with deflate, all with
// the same time (1980-01-01), so the same entries give the same bytes.
pub fn write_zip(entries: List<Entry>) -> Result<Bytes, Error>
// The files of a tar archive (a `.tar.gz` is `read_tar(decompress(data)?)`),
// in its order; folders and links are left out.
pub fn read_tar(data: Bytes) -> Result<List<Entry>, Error>
// A tar archive of the entries, each with mode 644 and time 0, so the
// same entries give the same bytes.
pub fn write_tar(entries: List<Entry>) -> Result<Bytes, Error>
```

- **An archive is a value:** `read_zip` gives every file with its bytes, `write_zip` takes them all at once. Files are read from and written to the disk with `Fs.read_bytes` and `Fs.write_bytes`.
- **A `.tar.gz` is two steps**, `archive::read_tar(archive::decompress(data)?)` and `archive::compress(archive::write_tar(entries)?)`; a `.zip` compresses each entry itself.
- **Unpacking has a limit**, 1 GiB unless `limit` says otherwise, so a small upload cannot unpack to fill the memory.
- **A name never leaves its folder:** an entry whose name starts with `/` or has a `..` part is `Invalid` when read and when written, so `path::join([dir, entry.name])` stays inside `dir`.
- **Its `Error` is the standard one:** `e.kind == ErrorKind::Invalid` after `use std/errors::{ErrorKind}`.
- **Folders and links are not entries:** a folder exists through the names of the files in it.

<!-- ignore: uses the leaf archive, which a single file cannot depend on; leafs/archive/tests/app runs the same calls -->
```rust,ignore
use archive::{Entry, Error}

fn backup(files: List<Entry>) -> Result<Bytes, Error> {
    Ok(archive::compress(archive::write_tar(files)?))
}

fn main() -> Result<(), Error> {
    let packed = backup([Entry { name: "notes/a.txt", data: Bytes.from_utf8("alpha") }])?
    let files = archive::read_tar(archive::decompress(packed)?)?
    for file in files {
        println("${file.name} ${file.data.len()}")
    }
    Ok(())
}
```
