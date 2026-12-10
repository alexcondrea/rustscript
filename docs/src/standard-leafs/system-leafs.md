# System Leafs (`crypto`, `fs`, `env`, `clock`, `proc`, `log`)

Every capability of a system Leaf can be discharged deterministically in `test` blocks via `mock <Capability> { ... } in { ... }`.

## `std/crypto`

Deterministic hashing has no effect and is a **function of the module**, called as `crypto::sha256(text)`. Argon2 password hashing and CSPRNG tokens draw on the system's randomness: they are methods of the capability `Crypto` and require `!Crypto`.

<!-- ignore: the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/crypto::{Crypto, Error}

// Functions of the module: no effect, called as `crypto::sha256(...)`
pub fn sha256(input: String) -> String
pub fn hmac_sha256(key: String, message: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool

// Methods of the capability: called as `Crypto.random_token()`
pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}
```

## `std/fs` (`!Fs`)

<!-- ignore: the contract of std/fs, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/fs::{Fs, FileInfo, Error}

// What `Fs.metadata` tells about a file or a folder.
pub struct FileInfo {
    // The length in bytes; 0 for a folder.
    pub size: Int,
    pub modified: DateTime,
    pub is_dir: Bool,
}

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    // Replaces the file, or adds to its end when `append` is `true`; a
    // missing file is created either way.
    fn write_text(path: String, content: String, append: Bool = false) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes, append: Bool = false) -> Result<(), Error>
    fn exists(path: String) -> Bool
    fn metadata(path: String) -> Result<FileInfo, Error>
    // The names in a folder, sorted.
    fn list_dir(path: String) -> Result<List<String>, Error>
    // Every file and folder below a folder, as paths relative to it joined
    // with `/`, sorted.
    fn walk(path: String) -> Result<List<String>, Error>
    fn create_dir_all(path: String) -> Result<(), Error>
    // A file, or a folder with all it holds.
    fn remove(path: String) -> Result<(), Error>
    // Moves a file or a folder; a file at `to` is replaced.
    fn rename(from: String, to: String) -> Result<(), Error>
    // Copies a file; a file at `to` is replaced.
    fn copy(from: String, to: String) -> Result<(), Error>
    // The folder of the system for temporary files.
    fn temp_dir() -> String
    // A new, empty folder inside `temp_dir()` with a name no other has,
    // which only the user running the program may open.
    fn create_temp_dir() -> Result<String, Error>
    // A new, empty file inside `temp_dir()` with a name no other has,
    // which only the user running the program may read.
    fn create_temp_file() -> Result<String, Error>
}
```

- **An error names the path and has a kind:** a missing file or folder is `NotFound`, one that is already there (`create_temp_*` aside, which pick another name) is `Conflict`, `read_text` of bytes that are not UTF-8 and `copy` of a folder are `Invalid`, anything else is `Internal`.
- **A file is a value:** it is read and written whole. A file too large to hold is read in parts by a program that splits it before, as a log is rotated; a text read whole is taken line by line with `text.lines()` (`std/text`).
- **Paths are joined and taken apart by [`std/path`](paths-and-archives.md)**, which touches no disk: `Fs.read_text(path::join([dir, name]))`.
- **Nothing is fenced in:** `Fs` reaches every path the user running the program may reach, `..` included. `Http.static_file` is the call that refuses a path outside its folder.

```rust
use std/fs::{Fs, Error}
use std/text

fn count_lines(dir: String) -> Result<Int, Error> !Fs {
    var total = 0
    for path in Fs.walk(dir)? {
        if path.ends_with(".rsx") {
            total = total + Fs.read_text("${dir}/${path}")?.lines().len()
        }
    }
    Ok(total)
}

fn main() -> Result<(), Error> !Fs {
    let dir = Fs.create_temp_dir()?
    Fs.write_text("${dir}/log.txt", "started\n", true)?
    println("${count_lines(dir)?} ${Fs.metadata("${dir}/log.txt")?.size}")
    Fs.remove(dir)
}
```

## `std/env` (`!Env`)

<!-- ignore: the contract of std/env, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/env::{Env, Error}

pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
    // The next line of the standard input, without its `\n` or `\r\n`, for
    // a program that asks and waits for an answer; `None` once the input
    // has ended.
    fn read_line() -> String?
    // The rest of the standard input, whole, for a program that reads its
    // input piped in: `Env.read_input()?.lines()`.
    fn read_input() -> Result<String, Error>
}
```

`Env.args()` is the arguments of the program, without the command that started it: `rsc run app.rsx export --all` gives `["export", "--all"]`, and a binary built by `rsc build` run as `./app export --all` gives the same. A run without arguments, `rsc dev` and `rsc test` give `[]`.

A program that reads what is piped into it takes the input whole and goes through its lines; a program that asks reads one answer at a time with `Env.read_line()`:

```rust
use std/env::{Env, Error}
use std/text

fn main() -> Result<(), Error> !Env {
    var words = 0
    for line in Env.read_input()?.lines() {
        words = words + line.words().len()
    }
    println("${words}")
    Ok(())
}
```

Variables of the running program are read, never set: setting one would change it for every request a server handles at the same time. A program started with `Proc.run` gets variables of its own through its `env` parameter.

## `std/clock` (`!Clock`)

<!-- ignore: the contract of std/clock, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/clock::{Clock}

pub capability Clock {
    fn now() -> DateTime
    fn unix_ms() -> Int
    fn sleep_ms(ms: Int)
    // Never goes back, unlike `now()`: the difference of two readings is
    // the time that passed between them.
    fn monotonic() -> Duration
    // The zone the machine is set to; UTC when it has none.
    fn local_zone() -> Zone
}
```

`Clock.now()` is the wall clock to the nanosecond, which a machine may set back. To measure how long something takes, read `Clock.monotonic()` before and after: `let start = Clock.monotonic()`, then `Clock.monotonic() - start` is a `Duration`. A deadline is a `DateTime` compared with `Clock.now()`, `Clock.now() < deadline`. `Clock.local_zone()` is the zone for showing a time to the person at the machine, `Clock.now().format("%H:%M", Clock.local_zone())`. The values a `DateTime`, `Duration`, `Date` and `Zone` have, and the calendar, zone and layout methods, are in [Times](../language/types-and-values.md#times).

## `std/proc` (`!Proc`)

<!-- ignore: the contract of std/proc, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/proc::{Proc, ProcOutput, Error}

pub struct ProcOutput {
    pub status: Int,
    pub stdout: String,
    pub stderr: String,
}

pub capability Proc {
    // Runs `program` with `args`, each handed over as it is (no shell), and
    // waits for it. `stdin` is what it reads, `dir` the folder it runs in,
    // `env` variables added to the ones this program has, and after
    // `timeout_ms` it is stopped and the call is an `Err`. A status other
    // than 0 is still `Ok`: the caller reads `status`.
    fn run(program: String, args: List<String> = [], stdin: String = "", dir: String = ".", env: Map<String, String> = {}, timeout_ms: Int? = None) -> Result<ProcOutput, Error>
}
```

- **No shell:** `Proc.run("git", ["commit", "-m", message])` hands `message` over as one argument, whatever it holds; a pipe or a `*` is written as `Proc.run("sh", ["-c", script])` where a shell is meant.
- **The status is the caller's:** a program that ends with status 3 gives `Ok` with `status: 3`. A program that cannot be found (or a `dir` that does not exist) is `NotFound`, one that may not be run `Invalid`.
- **Output is read whole**, as a text (bytes that are not UTF-8 are replaced). A program that runs on, a server, a watcher, is started with a `timeout_ms` or by the system's service manager.
- **A mock names every parameter**, `run(_program, _args, _, _, _, _) => ...`.

```rust
use std/proc::{Proc, Error}
use std/text

fn changed_files(dir: String) -> Result<List<String>, Error> !Proc {
    let out = Proc.run("git", ["status", "--porcelain"], "", dir, {}, Some(10000))?
    if out.status != 0 {
        return Err(Error { message: out.stderr.trim() })
    }
    let files = for line in out.stdout.lines() { line.slice(3) }
    Ok(files)
}

fn main() -> Result<(), Error> !Proc {
    println("${changed_files(".")?.len()}")
    Ok(())
}
```

## `std/log` (`!Log`)

<!-- ignore: the contract of std/log, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/log::{Log}

pub capability Log {
    fn info(message: String, fields: Map<String, String> = {})
    fn warn(message: String, fields: Map<String, String> = {})
    fn error(message: String, fields: Map<String, String> = {})
    fn debug(message: String, fields: Map<String, String> = {})
}
```
