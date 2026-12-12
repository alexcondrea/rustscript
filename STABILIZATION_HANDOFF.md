# Stabilization Handoff — Split, Soundness & Docs Pass

Before merging `stabilization` into `main`, please run a clean split and hardening pass without throwing away any of the work already built:

## 1. Extract Heavy Stdlib Modules into Standalone Capability Leaf Packages

Move the heavy, niche modules out of the core workspace into standalone Leaf packages (e.g. under `leafs/crypto-pki`, `leafs/archive`, or a sibling directory ready to move to a separate repo) so nothing is lost, then remove those heavy crates from the core workspace `Cargo.toml`:

- **Move out to standalone Leafs:**
  - PKI & asymmetric crypto (`rsa`, `num-bigint-dig`, `p256`, `p384`, `ed25519-dalek`, `x25519-dalek`, `x509-cert`, `der`, `pkcs8`, `spki`, `aes-gcm`, `chacha20poly1305`, `sha1`, `sha3`, `md-5`).
  - `std/archive` (`zip`, `tar`, `flate2`).
  - Niche binary codecs (`quoted-printable`, varints) if not needed by core.
- **Keep in core `std`:**
  - `sql`, `http`, `json`, `fs`, `env`, `clock`, `log`, `proc`, `random`.
  - `list`, `map`, `text`, `path`, `url`, `math`.
  - `jiff` (`Date`, `DateTime`, `Duration`, `Zone`), `base64`, `hex`, `csv`.
  - Everyday app crypto (`sha256`, `hmac_sha256`, Argon2 password hashing, `random_token`).
- **Tests:** Move the corresponding conformance tests into each extracted Leaf package so core `cargo test --workspace` stays fast and green.

## 2. Fix Remaining Soundness & Interop Bugs

- **Capability smuggling (`crates/typeck/src/lib.rs`, `Ty::Fn` arm in `unify`):**
  Reject `c2 ⊈ c1` when unifying function types instead of calling `self.require_capability(c)` in the enclosing scope (otherwise `!Fs` / `!Sql` closures can be coerced to pure `fn()` types and called from 0-capability functions). Add a conformance test proving capability smuggling is rejected.
- **TypeScript `null` vs `undefined` (`crates/leafs/src/dts.rs`, `field_to_ts`):**
  Emit `T?` struct/enum fields as `field?: T | null` (or `field: T | null`) so generated `types.d.ts` matches `Json.encode` outputting `null`, not `undefined`.

## 3. Sync Docs with Actual Implementation

- Fix `ROADMAP.md` still claiming SQL transactions are not available (now that `Sql.transaction` exists).
- Remove unimplemented claims about Tokio cooperative VM fiber suspension and a Wasm-ready Typed IR in `NORTH_STAR.md` and `ROADMAP.md` (document the current blocking / OS-thread model honestly until fibers and Typed IR exist).
- Rename "structural interfaces" to "interfaces", and fix stale `Http.static` / `v0.1` references in `README.md`, `ROADMAP.md`, and `AGENTS.md`.

## Verification

Run `cargo test --workspace` after each step and summarize the final diff plus the clean build-time delta.
