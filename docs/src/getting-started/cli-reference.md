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
| `rsc dev [file.rsx\|dir] [options]` | Run `main` and run it again whenever a source file changes, keeping `.rsc/types.d.ts` synced. |
| `rsc build [file.rsx\|dir] [-o out_bin]` | Bundle `.rsx` sources, pure packages, and native Leafs into a single standalone native binary. |
| `rsc doc [std/sql\|std/http\|...]` | Print compact, LLM-ready type and capability signatures for any standard Leaf. |
| `rsc types [file.rsx\|dir] [-o out.d.ts]` | Emit TypeScript `.d.ts` definitions for all `pub struct` and `pub enum` declarations. |

---

## `dev` and `build` Options

| Flag | Default | Description |
| :--- | :--- | :--- |
| `-o, --out <PATH>` | `./<app>` or stdout | Output executable path (`rsc build`) or `.d.ts` path (`rsc types`). |
| `--static <DIR>` | *(none)* | Folder of files that ship with the program (e.g. `web/dist`): `rsc dev` reads it from disk, `rsc build` bundles it into the executable. The program reads a file of it with `Fs.read_static(path)`, and `Http.static_file("web/dist", req)` answers a request from it, from the bundled copy in a built executable. |
| `--db <PATH>` | `RSC_DATABASE_URL` or `./app.db` | SQLite database file path of `rsc dev`, or `:memory:` for an in-memory one. |
| `--dts <PATH>` | `./.rsc/types.d.ts` | Output path for automatically synced TypeScript definitions during `rsc dev`. |

`rsc dev` checks the program, writes the TypeScript definitions and runs `main` in a process of its own. When a source file changes it checks the program again: a program that checks is written out and run again from `main`, one that does not has its errors printed while the running one goes on. A restart starts the program afresh, so `State` is empty and a `--db :memory:` database too; a database file keeps its data. A `main` that ends is not run again until a file changes.

A server is a call of `main`: `Http.serve(handle, HttpServer { address, tls, body_limit, request_timeout_ms })` (see `std/http`) says where it listens, whether it answers HTTPS and how large and long a request may be, the same under `rsc dev`, `rsc run` and in a built executable. A built executable runs `main` with the arguments it is given (`Env.args()`), with the database `RSC_DATABASE_URL` names, an in-memory one without it.

The environment variables `RSC_LOG_LEVEL` (`debug`, `info`, `warn`, `error`; default `info`) and `RSC_LOG_FORMAT` (`text` or `json`) set what `Log` and the server write to standard error; see `std/log`.
