# CLI Reference (`rsc`)

All commands accept either a single `.rsx` file or a project directory containing `rsc.toml` (defaulting to `.`).

A **warning** (phase `lint`) is advice about a program that is valid: `check`, `run`, `test`, `dev` and `build` print it and carry on, and `check --json` lists it with `"severity":"warning"`.

| Command | Description |
| :--- | :--- |
| `rsc init [dir]` | Initialize a new `rsc.toml` project with `src/main.rsx`. |
| `rsc add <spec> [--path <dir>]` | Add a pure `.rsx` or native Rust Leaf dependency (local path or git URL) to `rsc.toml`. |
| `rsc run [file.rsx\|dir]` | Lex, parse, typecheck, and execute `main()` in memory (`<10ms`). |
| `rsc test [file.rsx\|dir] [--filter <text>] [--cover]` | Discover and run all inline `test "..."` blocks with deterministic Leaf mocks; `--filter login` runs only the tests whose name contains `login`; `--cover` then prints per project file the share of statements the tests ran and the lines they did not reach (see [Coverage](../language/capabilities-testing.md#coverage)); a test that calls `skip("reason")` is listed as `SKIP` and does not fail the run and counts the others as filtered out. |
| `rsc test [file.rsx\|dir] --fuzz <text> [--fuzz-time 10s] [--fuzz-seed N]` | Fuzz the one test whose name contains `<text>` and calls `fuzz(seeds, check)`: `check` gets inputs changed at random from the seeds until the time is up (default 10s) or one fails; the shrunk failing input is printed escaped with its length, and the seed printed first repeats the run. |
| `rsc check [--json] [file.rsx\|dir]` | Typecheck `.rsx` sources and packages without executing. Pass `--json` for machine-readable diagnostics (ideal for IDEs and LLMs). |
| `rsc fix [file.rsx\|dir]` | Automatically apply unambiguous compiler fixes of errors and warnings (such as adding missing `!Capabilities` to function signatures). |
| `rsc fmt [--check\|--stdin] [file\|dir]` | Format `.rsx` sources in canonical zero-config style. Use `--check` in CI or `--stdin` from editors. |
| `rsc symbols [--json] [file.rsx\|dir]` | Index project symbols, types, and spans for IDE hover and go-to-definition. |
| `rsc dev [file.rsx\|dir] [options]` | Start live-reload HTTP server and keep `.rsc/types.d.ts` synced on every save. |
| `rsc build [file.rsx\|dir] [-o out_bin]` | Bundle `.rsx` sources, pure packages, and native Leafs into a single standalone native binary. |
| `rsc doc [std/sql\|std/http\|...]` | Print compact, LLM-ready type and capability signatures for any standard Leaf. |
| `rsc types [file.rsx\|dir] [-o out.d.ts]` | Emit TypeScript `.d.ts` definitions for all `pub struct` and `pub enum` declarations. |

---

## `dev` and `build` Options

| Flag | Default | Description |
| :--- | :--- | :--- |
| `-o, --out <PATH>` | `./<app>` or stdout | Output executable path (`rsc build`) or `.d.ts` path (`rsc types`). |
| `--port <PORT>` | `3000` | Port for the `rsc dev` HTTP server. |
| `--static <DIR>` | *(none)* | Static asset directory to serve (e.g. `./web/dist`); `rsc build` bundles it into the executable. The program reads its files with `Fs.read_static(path)`. |
| `--db <PATH>` | `RSC_DATABASE_URL` or `./app.db` | SQLite database file path, or `:memory:` for ephemeral runs. |
| `--tls-cert <FILE>` | `RSC_TLS_CERT` or *(none)* | PEM certificate chain; with `--tls-key` the server answers HTTPS only (TLS 1.2 and 1.3), with HTTP/2 for a client that picks `h2` in the handshake (ALPN) and HTTP/1.1 for any other. Without both it answers plain HTTP, HTTP/1.1 only. The server reads both files again at the first handshake after either changed, so a renewed certificate is served without a restart; a pair that cannot be read or does not fit is logged and the previous one served. |
| `--tls-key <FILE>` | `RSC_TLS_KEY` or *(none)* | PEM private key of the certificate (PKCS#8, PKCS#1 or SEC1). |
| `--tls-client-ca <FILE>` | `RSC_TLS_CLIENT_CA` or *(none)* | PEM certificate authorities; with it the server takes only a client that proves itself with a certificate one of them signed (mutual TLS), and `routes` gets that certificate as DER in `req.client_cert`. Needs `--tls-cert` and `--tls-key`. |
| `--body-limit <BYTES>` | `RSC_BODY_LIMIT` or `10485760` (10 MiB) | The largest request body the server takes; a larger one is a `400`. |
| `--request-timeout <MS>` | `RSC_REQUEST_TIMEOUT` or *(no limit)* | The longest a request may run, in milliseconds above zero; one that runs longer is a `503`, and its program stops at its next capability call. |
| `--dts <PATH>` | `./.rsc/types.d.ts` | Output path for automatically synced TypeScript definitions during `rsc dev`. |

The server of `rsc dev` and of a built executable stops on Ctrl-C or `SIGTERM` gracefully: it takes no new connection and answers the requests already running before it exits. A request body larger than the body limit (10 MiB unless `--body-limit` says otherwise) is a `400`. With `--request-timeout <ms>` a request still running after that time is answered `503` with `{"error":"the request took too long"}`, and its program, also the tasks of `concurrent` it started, stops with a runtime error at its next capability call, so no effect of it happens after the answer; an open `Sql.transaction` rolls back. Work that calls no capability (a long loop) runs to its end, and a capability call that has started (a `Clock.sleep_ms`, a query) finishes first; a streamed answer (`http::sse_stream`) is not limited once `routes` has returned it. The TLS, body-limit and request-timeout flags are given to a built executable when it starts, as `--port` and `--db` are: `./app --tls-cert cert.pem --tls-key key.pem --tls-client-ca clients.pem`.

The environment variables `RSC_LOG_LEVEL` (`debug`, `info`, `warn`, `error`; default `info`) and `RSC_LOG_FORMAT` (`text` or `json`) set what `Log` and the server write to standard error; see `std/log`.
