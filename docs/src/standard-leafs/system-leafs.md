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
use std/fs::{Fs, Error}

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    fn write_text(path: String, content: String) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes) -> Result<(), Error>
    fn exists(path: String) -> Bool
    fn list_dir(path: String) -> Result<List<String>, Error>
    fn create_dir_all(path: String) -> Result<(), Error>
    fn remove(path: String) -> Result<(), Error>
    fn temp_dir() -> String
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
}
```

`Env.args()` is the arguments of the program, without the command that started it: `rsc run app.rsx export --all` gives `["export", "--all"]`, and a binary built by `rsc build` run as `./app export --all` gives the same. A run without arguments, `rsc dev` and `rsc test` give `[]`.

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
    fn run(program: String, args: List<String> = []) -> Result<ProcOutput, Error>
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
