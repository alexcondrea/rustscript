# Stabilization Handoff — Exact Split, Soundness & Docs Spec

Execute this pass on `stabilization` without asking further scoping questions. Every module, symbol, and crate decision is finalized below.

---

## 1. Exact Core `std` vs. Extracted Leaf Split

### A. Keep 100% UNCHANGED in Core `std` (Do NOT touch or move)
- `std/sql`
- `std/http`
- `std/json`
- `std/fs`
- `std/env`
- `std/clock` (and `jiff` `Date`, `DateTime`, `Duration`, `Zone`)
- `std/log`
- `std/proc`
- `std/random`
- `std/list`
- `std/map`
- `std/text`
- `std/path`
- `std/url`
- `std/math`
- `std/encoding` (pure Rust, zero heavy crates — keep `parse_csv`, `build_csv`, `parse_pem`, `build_pem`, and `Bytes` codecs as-is)
- All `Bytes` / `Int` / `Float` / `Decimal` built-in methods and operators already implemented in `vm`.

### B. Trim `std/crypto` in Core (Keep ONLY Everyday App Crypto)
Keep in `crates/leafs/src/contracts/std_crypto.rsx` and `crates/leafs/src/crypto.rs`:
- `ErrorKind`, `Error`
- `pub enum Hash { Sha256, Sha384, Sha512 }`
- `pub fn hash(data: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes`
- `pub fn hmac(key: Bytes, message: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes`
- `pub fn constant_time_equal(a: Bytes, b: Bytes) -> Bool`
- `pub fn hkdf(secret: Bytes, salt: Bytes, info: Bytes, length: Int, algorithm: Hash = Hash::Sha256) -> Result<Bytes, Error>`
- `pub fn verify_password(password: String, hash: String) -> Bool`
- `pub capability Crypto`:
  - `fn hash_password(password: String) -> Result<String, Error>`
  - `fn random_token(bytes: Int = 32) -> String`

Keep these crypto crates in root `Cargo.toml`: `sha2`, `hmac`, `hkdf`, `subtle`, `argon2`.

### C. Extract into Standalone Leaf #1: `leafs/crypto-pki/`
Move all removed `std/crypto` functionality here so zero code is lost:
- Legacy/extra hashes & XOF: `Md5`, `Sha1`, `Sha224`, `Sha3_224`, `Sha3_256`, `Sha3_384`, `Sha3_512`, `shake`
- Checksums: `Checksum`, `checksum`
- `pbkdf2`
- AEAD ciphers: `Cipher`, `seal`, `open`
- Asymmetric keys, signatures, encryption, ECDH, X.509: `KeyKind`, `RsaPadding`, `PrivateKey`, `PublicKey`, `Certificate`, `parse_private_key`, `parse_public_key`, `public_key`, `generate_key`, `sign`, `verify`, `encrypt`, `decrypt`, `shared_secret`, `parse_certificate`, `issued_by`
- Remove from root `Cargo.toml`: `sha1`, `sha3`, `md-5`, `pbkdf2`, `crc`, `adler2`, `aes-gcm`, `chacha20poly1305`, `ed25519-dalek`, `x25519-dalek`, `p256`, `p384`, `pkcs8`, `spki`, `der`, `rsa`, `x509-cert`, and `[profile.dev.package.num-bigint-dig]`.

### D. Extract into Standalone Leaf #2: `leafs/archive/`
Move the entire `std/archive` module here:
- `Compression`, `Entry`, `compress`, `decompress`, `read_zip`, `write_zip`, `read_tar`, `write_tar`
- Remove `std/archive` from `crates/leafs` (`std_contracts.rs`, `std_modules.rs`, `contracts/std_archive.rsx`).
- Remove from root `Cargo.toml`: `flate2`, `tar`, `zip`.

### E. Exact Packaging & Wire-Format Rules for Extracted Leafs
- Each extracted Leaf (`leafs/crypto-pki/` and `leafs/archive/`) is a standalone source-based `rsc.toml` (`kind = "leaf"`) package with `contract.rsx` and its own Rust `cdylib` `Cargo.toml` (do **not** add them to root workspace `members`, so core `cargo build` / `cargo test` never compiles them).
- Do **not** commit compiled `.so`/`.dylib`/`.dll` binaries to git.
- Keep `rsc-leaf-sdk`'s current wire format as-is during this pass (binary wire format is a separate follow-up).
- Move the corresponding conformance tests for removed `std/archive` and `std/crypto` APIs into `leafs/archive/` and `leafs/crypto-pki/` (and update `docs/` / `ROSETTA_STONE.md` so doc-tests pass).

---

## 2. Fix Remaining Soundness & Interop Bugs

1. **Capability smuggling (`crates/typeck/src/lib.rs`, `Ty::Fn` arm in `unify`):**
   Reject `c2 ⊈ c1` when unifying function types instead of calling `self.require_capability(c)` in the enclosing scope (otherwise `!Fs` / `!Sql` closures can be coerced to pure `fn()` types and called from 0-capability functions). Add a conformance test proving capability smuggling is rejected.
2. **TypeScript `null` vs `undefined` (`crates/leafs/src/dts.rs`, `field_to_ts`):**
   Emit `T?` struct/enum fields as `field?: T | null` (or `field: T | null`) so generated `types.d.ts` matches `Json.encode` outputting `null`, not `undefined`.

---

## 3. Sync Docs with Actual Implementation

- Fix `ROADMAP.md` still claiming SQL transactions are not available (now that `Sql.transaction` exists).
- Remove unimplemented claims about Tokio cooperative VM fiber suspension and a Wasm-ready Typed IR in `NORTH_STAR.md` and `ROADMAP.md` (document the current blocking / OS-thread model honestly until fibers and Typed IR exist).
- Rename "structural interfaces" to "interfaces", and fix stale `Http.static` / `v0.1` references in `README.md`, `ROADMAP.md`, and `AGENTS.md`.

---

## Verification

Run `cargo test --workspace` after each step and summarize the final diff plus the clean build-time delta.

---

## Context & Review Notes (FYI — Not TODOs for This Pass)

The items below are background observations from the architectural review of `origin/stabilization` (`adac865`). Keep them in mind so changes don't paint us into a corner, **but do not expand scope to implement them in this pass**:

- **Already fixed on `stabilization` (keep intact):** Real folder-based modules & `pub` visibility checks, `crates/conformance` + doc-snippet compiler tests, `IndexMap`-backed `Map`, `jiff` `Date`/`Duration`/`Zone`, `Sql.transaction` with `Condvar` serialization + panic rollback, URL-decoded HTTP query params, multi-`Set-Cookie`, `/* ... */` preservation in `rsc fmt`, closure `var`-mutation & `break`/`continue` bans, and test-only `mock`.
- **SQLite concurrency trade-off (`crates/leafs/src/sql.rs`):** `Sql.transaction` safely prevents interleaving via `Condvar`, but all queries still share one `Arc<Mutex<Connection>>`, so an open transaction blocks concurrent read-only requests until it finishes. (Future v0.4 candidate: WAL mode + reader pool.)
- **Dynamic `.so` Leaf FFI & security model (`crates/leaf-sdk`, `crates/pkg/src/loader.rs`):** External Leafs currently double-serialize through UTF-8 JSON across `extern "C"` (`Value::Bytes` encodes as a JSON integer array `[137, 80, ...]`), execute unsandboxed via `dlopen`, cannot cross-compile inside `rsc build`, and do not verify `rsc.lock` digests before loading.
- **Timezone DB binary size (`Cargo.toml`):** `jiff` currently enables `tzdb-bundle-always`, which embeds the full IANA timezone database into `rsc`; `tz-system` alone is lighter if bundled zones aren't needed on all targets.
- **Hyper-strict "One Way" errors vs. LLM `pass@1`:** `stabilization` turned several common idioms into hard errors (banning `.map()`/`.filter()`, `+` on `String`, `Option<T>`, `Unit`, `.get()`/`.insert()`, `.to_string()`, `.clone()`, `match` on `Bool`, unused bindings/vars/effects). `benchmarks/RESULTS.md` has not been re-run against these rules yet (and still has 4 `.rsx` tasks with no TS/Go/Rust baselines), so their net effect on zero-shot `pass@1` vs. `pass@2` is still unmeasured.
- **`<Html>` static text ergonomics:** Requiring quotes around static text inside tags (`<h1>"Hello"</h1>`) continues to fight LLM JSX/HTML pretraining and is worth revisiting separately once benchmarks are re-run.
- **Untyped IR & blocking concurrency (`crates/ir`, `crates/vm`):** `IrFunction`/`IrExpr` still carry no resolved `Ty`s (blocking a future Wasm/WIT backend) and `rsc-vm` has no Tokio fiber suspension (`spawn_blocking` + `std::thread::scope`). Covered by the doc-sync item above for now; actual async/Typed-IR work belongs to a later milestone.
