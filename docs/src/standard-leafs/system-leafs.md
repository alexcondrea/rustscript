# System Leafs (`crypto`, `fs`, `env`, `clock`, `proc`, `log`)

Every capability of a system Leaf can be discharged deterministically in `test` blocks via `mock <Capability> { ... } in { ... }`.

## `std/crypto`

Deterministic hashing has no effect and is a **function of the module**, called as `crypto::sha256(text)`. Argon2 password hashing and CSPRNG tokens draw on the system's randomness: they are methods of the capability `Crypto` and require `!Crypto`.

```rust
use std/crypto::{Crypto, Error}

// Functions of the module: no effect, called as `crypto::sha256(...)`
pub fn sha256(input: String) -> String
pub fn hmac_sha256(key: String, message: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool

// Methods of the capability: called as `Crypto.random_token()`
pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error> !Crypto
    fn random_token(bytes: Int = 32) -> String !Crypto
}
```

## `std/fs` (`!Fs`)

```rust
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

```rust
use std/env::{Env, Error}

pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
}
```

## `std/clock` (`!Clock`)

```rust
use std/clock::{Clock}

pub capability Clock {
    fn now() -> DateTime
    fn unix_ms() -> Int
    fn sleep_ms(ms: Int)
}
```

## `std/proc` (`!Proc`)

```rust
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

```rust
use std/log::{Log}

pub capability Log {
    fn info(message: String, fields: Map<String, String> = {})
    fn warn(message: String, fields: Map<String, String> = {})
    fn error(message: String, fields: Map<String, String> = {})
    fn debug(message: String, fields: Map<String, String> = {})
}
```
