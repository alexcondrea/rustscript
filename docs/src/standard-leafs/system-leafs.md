# System Leafs (`crypto`, `fs`, `env`, `clock`, `proc`, `log`)

Every capability of a system Leaf can be discharged deterministically in `test` blocks via `mock <Capability> { ... } in { ... }`.

## `std/crypto`

Hashes and what else only computes are **functions of the module**, called as `crypto::hash(data)`. Argon2 password hashing and CSPRNG tokens draw on the system's randomness: they are methods of the capability `Crypto` and require `!Crypto`. The whole module is on its own page: [Cryptography](crypto.md).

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
    // The permission bits, as `chmod` reads them in octal: octal `644` is
    // `Int.parse("644", 8)`, 420; `mode.to_base(8)` shows them.
    pub mode: Int = 0,
}

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    // Replaces the file, or adds to its end when `append` is `true`; a
    // missing file is created either way.
    fn write_text(path: String, content: String, append: Bool = false) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes, append: Bool = false) -> Result<(), Error>
    fn exists(path: String) -> Bool
    // What a path is; a link answers for what it points to.
    fn metadata(path: String) -> Result<FileInfo, Error>
    // Sets the permission bits of a file or a folder, as `chmod` does.
    fn set_mode(path: String, mode: Int) -> Result<(), Error>
        requires mode >= 0 && mode <= 4095 else "a mode is permission bits from 0 to 4095 (octal 7777)"
    // Makes `path` a symbolic link to `target`, which need not exist; a
    // relative `target` is read from the folder of `path`.
    fn link(target: String, path: String) -> Result<(), Error>
    // The target a symbolic link points to, as it was written; a path
    // that is not a link is `Invalid`.
    fn read_link(path: String) -> Result<String, Error>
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
    // A file of the folder given to `rsc dev --static <dir>`, or bundled
    // into the executable by `rsc build --static <dir>`, by its path inside
    // that folder (`"emails/welcome.html"`). A path that leaves the folder
    // is `Invalid`; a missing file, or a program run without such a folder,
    // `NotFound`.
    fn read_static(path: String) -> Result<Bytes, Error>
}
```

- **An error names the path and has a kind:** a missing file or folder is `NotFound`, one that is already there (`create_temp_*` aside, which pick another name) is `Conflict`, `read_text` of bytes that are not UTF-8, `copy` of a folder and `read_link` of a path that is not a link are `Invalid`, anything else is `Internal`. `Http.serve` keeps the path from the client: passed on from its handler with `?`, such an error is answered with the text of its status (`{"error":"not found"}`) and its message goes to the log.
- **A file is a value:** it is read and written whole. A file too large to hold is read in parts by a program that splits it before, as a log is rotated; a text read whole is taken line by line with `text.lines()` (`std/text`).
- **Files that ship with the program** (mail templates, seed data) go in the `--static` folder: `rsc dev --static assets` reads them from the folder, `rsc build --static assets` bundles them into the executable, and `Fs.read_static("mail/welcome.html")?.to_utf8()` reads them in both; `Http.static_file("assets", req)` answers a request from them, from the bundled copy in the executable. `rsc run` and `rsc test` have no such folder: a test mocks `Fs`.
- **Paths are joined and taken apart by [`std/path`](paths-and-archives.md)**, which touches no disk: `Fs.read_text(path::join([dir, name]))`.
- **Nothing is fenced in:** `Fs` reaches every path the user running the program may reach, `..` included. `Http.static_file` and `Fs.read_static` are the calls that refuse a path outside their folder.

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

// A user of the system, as `Env.lookup_user` finds it.
pub struct UserInfo {
    // The login name.
    pub name: String,
    pub id: Int,
    // The id of the user's own group.
    pub group_id: Int,
    // The full name, empty when the system has none.
    pub full_name: String,
    pub home_dir: String,
}

// A group of the system, as `Env.lookup_group` finds it.
pub struct GroupInfo {
    pub name: String,
    pub id: Int,
}

pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
    // The home folder of the user running the program (`$HOME`, else the
    // user database); `NotFound` when there is none.
    fn home_dir() -> Result<String, Error>
    // The login name of the user running the program; `NotFound` when the
    // system knows none.
    fn user_name() -> Result<String, Error>
    // The numeric ids of the user and the group running the program, as
    // file owners and `id -u`/`id -g` give them; `NotFound` on a system
    // without them (Windows).
    fn user_id() -> Result<Int, Error>
    fn group_id() -> Result<Int, Error>
    // The ids of every group the user running the program belongs to, its
    // own group first, as `id -G` gives them.
    fn group_ids() -> Result<List<Int>, Error>
    // A user or a group of the system by its name or its id;
    // `Env.lookup_user_by_id(Env.user_id()?)` is the one running the
    // program. One the system does not know is `NotFound`, and so is every
    // one on a system without users and groups (Windows).
    fn lookup_user(name: String) -> Result<UserInfo, Error>
    fn lookup_user_by_id(id: Int) -> Result<UserInfo, Error>
    fn lookup_group(name: String) -> Result<GroupInfo, Error>
    fn lookup_group_by_id(id: Int) -> Result<GroupInfo, Error>
    // The name of the machine, as the system reports it.
    fn hostname() -> Result<String, Error>
    // The next line of the standard input, without its `\n` or `\r\n`, for
    // a program that asks and waits for an answer; `None` once the input
    // has ended.
    fn read_line() -> String?
    // The rest of the standard input, whole, for a program that reads its
    // input piped in: `Env.read_input()?.lines()`.
    fn read_input() -> Result<String, Error>
    // Ends the program at once with `status` (0 success, else failure)
    // for the shell or the program that started it; nothing after the call
    // runs. A program that just ends, or whose `main` returns `Err`, ends
    // with 0 or 1 without it.
    fn exit(status: Int)
        requires status >= 0 && status <= 255 else "an exit status runs from 0 to 255"
}
```

`Env.args()` is the arguments of the program, without the command that started it: `rsc run app.rsx export --all` gives `["export", "--all"]`, and a binary built by `rsc build` run as `./app export --all` gives the same. A run without arguments, `rsc dev` and `rsc test` give `[]`.

`env::parse_args(Env.args())` takes them apart into `Args { flags: Map<String, String>, positional: List<String> }`. A flag is written `--name=value` or `--name` (its value is then `"true"`); there is no `--name value`, which could not be told from a flag followed by an argument. Everything after `--`, a lone `-` and negative numbers are positional. A flag given twice and a short flag such as `-v` are `Invalid`:

```rust
use std/env::{Env, Error}

fn main() -> Result<(), Error> !Env {
    // ./app --port=9000 --verbose in.txt
    let args = env::parse_args(Env.args())?
    let port = args.flags["port"] ?? "8080"
    let verbose = args.flags["verbose"] == Some("true")
    for file in args.positional {
        println("${file} on ${port}, verbose ${verbose}")
    }
    Ok(())
}
```

The users and groups of the system are found by name or by id; the one running the program is `Env.lookup_user_by_id(Env.user_id()?)`, and `Env.group_ids()` lists every group it belongs to. A user or group the system does not know is `NotFound`:

```rust
use std/env::{Env, Error, ErrorKind}
use std/list

fn may_deploy(name: String) -> Result<Bool, Error> !Env {
    let user = Env.lookup_user(name)?
    let deployers = Env.lookup_group("deploy")?
    Ok(user.group_id == deployers.id || Env.group_ids()?.contains(deployers.id))
}

fn main() -> Result<(), Error> !Env {
    match Env.lookup_user_by_id(Env.user_id()?) {
        Ok(me) => println("${me.name} (${me.full_name}) lives in ${me.home_dir}"),
        Err(e) if e.kind == ErrorKind::NotFound => println("no user database here"),
        Err(e) => return Err(e),
    }
    println("${may_deploy("ada")}")
    Ok(())
}
```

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

A program tells the shell more than success or failure with `Env.exit(status)`, from any function that declares `!Env`; a test mocks `Env` and records the status instead. A request of `Http.serve` that calls it fails as any runtime error does (status 500), and the server keeps running.

```rust
use std/env::{Env}

fn check(problems: Int) !Env {
    if problems > 0 {
        println("${problems} problems")
        Env.exit(2)
    }
}

fn main() !Env {
    check(0)
    println("clean")
}

test "problems end the program with status 2" {
    var status = 0
    mock Env {
        exit(code) => {
            status = code
        }
    } in {
        check(3)
    }
    assert_eq(status, 2)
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
- **The status is the caller's:** a program that ends with status 3 gives `Ok` with `status: 3`. A program that cannot be found (or a `dir` that does not exist) is `NotFound`, one that may not be run `Invalid`. The message names the program and the folder; `rsc dev` sends the client only the text of the status, as for `Fs`.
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

Every line goes to standard error. Two environment variables set how, for
the program's own lines and for the ones `Http.serve` writes about where it
serves and about failed requests:

- `RSC_LOG_LEVEL` = `debug`, `info` (default), `warn` or `error`: lines below
  it are dropped, so `Log.debug` is silent until `RSC_LOG_LEVEL=debug`.
- `RSC_LOG_FORMAT` = `text` (default) or `json`. Text is
  `[INFO] user signed in id=42 name="Ana Pop"` (a value with a space, `=` or
  `"` is quoted); JSON is one object per line,
  `{"time":"2026-01-02T03:04:05.123Z","level":"INFO","msg":"user signed in","id":"42"}`,
  for a log collector.

In a test, `mock Log { ... }` records or drops the lines like any other
capability.

## `std/state` (`!State`)

Values kept by name for as long as the program runs, shared by every
request of `Http.serve` and by every `concurrent` task. `rsc dev` runs the
program again when a file changes, so the values start empty after it.
There is no lock and no channel: a change goes through `State.update`, whose
function sees the newest value and runs while no other `update` or `set` of
that name does.

```rust
use std/http::{Http, Request, Response, Error}
use std/state::{State}

fn count_visit() -> Int !State {
    State.update("visits", 0, fn(n) { n + 1 })
}

fn load_greeting() -> String {
    "hello"
}

fn greeting() -> String !State {
    // `load_greeting` runs for the first caller only, as `sync.Once` would.
    State.get_or_init("greeting", load_greeting)
}

pub fn main() -> Result<(), Error> !Http, !State {
    Http.serve(routes)
}

pub fn routes(req: Request) -> Result<Response, Error> !State {
    match req.path {
        "/debug/visits" => {
            let visits: Int? = State.get("visits")
            Ok(http::json({ "visits": visits ?? 0 }))
        }
        _ => Ok(http::text("${greeting()}, visitor ${count_visit()}")),
    }
}

test "the tenth visitor" {
    let n = mock State {
        update(_name, _initial, change) => change(9),
    } in { count_visit() }
    assert_eq(n, 10)
}
```

- `State.get<T>(name) -> T?`, `State.set(name, value)`: the type comes from
  the call (`let visits: Int? = State.get("visits")`).
- `State.update(name, initial, change) -> T` and `State.get_or_init(name,
  init) -> T` keep the name claimed while their function runs. Calling one
  of them inside such a function, or `set` of the claimed name, stops the
  program with a message instead of waiting forever.
- Each name holds one type; reading it as another stops the program.
- A test reaches `State` only through `mock State`, so tests never share
  values.

