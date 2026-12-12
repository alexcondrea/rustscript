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
- **Packaging format:** Structure each extracted Leaf as a standard source-based `rsc.toml` (`kind = "leaf"`) package with `contract.rsx` and a Rust `cdylib` `Cargo.toml` (compiled on demand by `rsc` into a cached `.so`/`.dylib`/`.dll`). Do **not** commit compiled `.so`/`.dylib`/`.dll` binaries to git (keep `prebuilt/` for future release distribution).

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
