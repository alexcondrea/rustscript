# Agent Guide & Rosetta Stone (`llm-lang-bench`)

This repository contains the **Gleam + Leafs Framework** (`framework/`) and isolated benchmark applications (`apps/<name>/`) running on **Bun** (`target = "javascript"`, `runtime = "bun"`).

---

## 1. Golden Rules (Enforced by `bun run check`)

1. **Application Workspace (`apps/<app>/src/app/*.gleam` & `apps/<app>/test/*`)**: Write 100% of your routes, domain types, validation, matching logic, HTML/HTMX views, OpenAPI documents, and tests inside the target app's `src/app/` and `test/` folders.
2. **Protected Framework (`framework/*`, `AGENTS.md`, `gleam.toml`, `package.json`)**: Do **not** modify or add files in `framework/` or modify project manifests. The guardrail verifies SHA-256 checksums of all protected files.
3. **Strict Purity**: `@external`, `todo`, `panic`, and `let assert` are **banned** inside `src/app/`. Only `gleam/*`, `leafs/*`, and `app/*` modules may be imported.
4. **Effects as Data (`leafs/fx`)**: Route handlers are pure functions `Request -> Effect(Response)`. All side effects (SQL queries, atomic batch transactions, outbound HTTP `fetch`, env vars, clock, random tokens, logs) are returned as `Effect` values and executed by the runtime (or by `fx.run_world` in deterministic tests).

---

## 2. The 150-Line Rosetta Stone (Compilable Gleam Primer)

> Every code block in this section is extracted and compiled with `gleam build --warnings-as-errors` during `bun run check`.

Gleam has only **6 core constructs**:

```gleam
// 1. TYPES & ADTs (No null, no exceptions, no classes)
pub type Priority {
  Low
  Medium
  High
}

pub type Task {
  Task(id: String, title: String, priority: Priority)
}

// 2. FUNCTIONS (Pure functions only)
pub fn score_task(task: Task) -> Int {
  // 3. CASE / PATTERN MATCHING (Compiler strictly enforces exhaustiveness)
  case task.priority {
    Low -> 10
    Medium -> 20
    High -> 50
  }
}

// 4. PIPELINES (|>)
pub fn total_score(tasks: List(Task)) -> Int {
  tasks
  |> list.map(score_task)
  |> int.sum
}

// 5. LET BINDINGS
pub fn create_task(title: String) -> Task {
  let id = "tsk_123"
  Task(id: id, title: title, priority: Medium)
}

// 6. USE (Monadic unwrapping for Result, Option, and Effect)
pub fn parse_input(raw: String) -> Result(Task, String) {
  use payload <- result.try(
    json.parse(raw) |> result.replace_error("Invalid JSON"),
  )
  use title <- result.try(
    json.get_string(payload, "title")
    |> result.replace_error("Missing title"),
  )
  Ok(create_task(title))
}
```

### Writing an Effectful Route Handler with `leafs/fx`
```gleam
pub fn handle_create_task(req: http.Request) -> fx.Effect(http.Response) {
  // Unwrap a Result or short-circuit immediately with an error Response:
  use task <- fx.try(parse_input(req.body), fn(msg) {
    http.json(
      422,
      json.object([#("error", json.string(msg))]) |> json.to_string,
    )
  })

  // Generate a random token, run parameterized SQL, and return Response:
  use new_id <- fx.random_token("tsk_", 8)
  use _ <- fx.sql_run(
    "INSERT INTO tasks (id, title) VALUES (?, ?)",
    [sql.Text(new_id), sql.Text(task.title)],
  )

  fx.done(
    http.json(
      201,
      json.object([
        #("id", json.string(new_id)),
        #("title", json.string(task.title)),
      ])
      |> json.to_string,
    ),
  )
}
```

---

## 3. Framework Leafs Reference (`leafs/*`)

### `leafs/fx` (Effects as Data & Deterministic Test Interpreter)
```gleam
pub type Effect(a)
pub type World

pub fn done(value: a) -> Effect(a)
pub fn fetch(req: http.OutboundRequest, next: fn(Result(http.Response, String)) -> Effect(a)) -> Effect(a)
pub fn sql_exec(sql_str: String, next: fn(Result(Nil, String)) -> Effect(a)) -> Effect(a)
pub fn sql_run(sql_str: String, params: List(sql.SqlVal), next: fn(Result(Int, String)) -> Effect(a)) -> Effect(a)
pub fn sql_batch(statements: List(sql.Statement), next: fn(Result(Int, String)) -> Effect(a)) -> Effect(a)
pub fn sql_query(sql_str: String, params: List(sql.SqlVal), next: fn(Result(List(sql.Row), String)) -> Effect(a)) -> Effect(a)
pub fn env(key: String, next: fn(Option(String)) -> Effect(a)) -> Effect(a)
pub fn now_unix(next: fn(Int) -> Effect(a)) -> Effect(a)
pub fn random_token(prefix: String, bytes: Int, next: fn(String) -> Effect(a)) -> Effect(a)
pub fn log(message: String, next: fn(Nil) -> Effect(a)) -> Effect(a)
pub fn try(res: Result(ok, err), on_error: fn(err) -> a, next: fn(ok) -> Effect(a)) -> Effect(a)
pub fn map(effect: Effect(a), f: fn(a) -> b) -> Effect(b)
pub fn then(effect: Effect(a), next: fn(a) -> Effect(b)) -> Effect(b)

// Deterministic in-memory test runner (zero network calls):
pub fn default_world(db: sql.Db) -> World
pub fn with_env(world: World, key: String, val: String) -> World
pub fn with_fake_fetch(world: World, handler: fn(http.OutboundRequest) -> Result(http.Response, String)) -> World
pub fn with_clock(world: World, unix_ts: Int) -> World
pub fn run_world(effect: Effect(a), world: World) -> a
```

### `leafs/http` (Inbound/Outbound HTTP, Forms, Cookies, Origin, Test Builders)
```gleam
pub type Method { Get Post Patch Put Delete Options Head Other(String) }
pub type Request {
  Request(
    method: Method,
    path: String,
    path_segments: List(String),
    headers: List(#(String, String)),
    query: List(#(String, String)),
    body: String,
  )
}
pub type Response { Response(status: Int, headers: List(#(String, String)), body: String) }
pub type OutboundRequest { OutboundRequest(method: Method, url: String, headers: List(#(String, String)), body: String) }

pub fn outbound_get(url: String, headers: List(#(String, String))) -> OutboundRequest
pub fn outbound_post(url: String, headers: List(#(String, String)), body: String) -> OutboundRequest

pub fn text(status: Int, body: String) -> Response
pub fn json(status: Int, body: String) -> Response
pub fn html(status: Int, body: String) -> Response
pub fn redirect(to: String) -> Response
pub fn set_header(res: Response, key: String, val: String) -> Response

pub fn get_header(req: Request, key: String) -> Result(String, Nil)
pub fn base_url(req: Request) -> String
pub fn get_query(req: Request, key: String) -> Result(String, Nil)
pub fn get_bearer_token(req: Request) -> Result(String, Nil)
pub fn parse_form(body: String) -> List(#(String, String))
pub fn get_form_field(req: Request, key: String) -> Result(String, Nil)
pub fn get_cookie(req: Request, name: String) -> Result(String, Nil)
pub fn set_cookie(res: Response, name: String, val: String) -> Response
pub fn clear_cookie(res: Response, name: String) -> Response

pub fn test_get(path: String) -> Request
pub fn test_post(path: String, body: String) -> Request
pub fn test_post_form(path: String, fields: List(#(String, String))) -> Request
pub fn test_patch(path: String, body: String) -> Request
pub fn test_with_header(req: Request, key: String, val: String) -> Request
pub fn test_with_bearer(req: Request, token: String) -> Request
pub fn test_with_cookie(req: Request, name: String, val: String) -> Request
```

### `leafs/sql` (Parameterized SQLite, Transactions & Row Decoders)
```gleam
pub type Db
pub type Row
pub type SqlVal { Text(String) Int(Int) Float(Float) Bool(Bool) Null }
pub type Statement { Statement(sql: String, params: List(SqlVal)) }

pub fn statement(sql: String, params: List(SqlVal)) -> Statement
pub fn open(path: String) -> Db
pub fn exec(db: Db, sql: String) -> Result(Nil, String)
pub fn run(db: Db, sql: String, params: List(SqlVal)) -> Result(Int, String)
pub fn batch(db: Db, statements: List(Statement)) -> Result(Int, String)
pub fn query(db: Db, sql: String, params: List(SqlVal)) -> Result(List(Row), String)

pub fn get_string(row: Row, col: String) -> Result(String, Nil)
pub fn get_int(row: Row, col: String) -> Result(Int, Nil)
pub fn get_float(row: Row, col: String) -> Result(Float, Nil)
pub fn get_bool(row: Row, col: String) -> Result(Bool, Nil)
pub fn get_optional_string(row: Row, col: String) -> Option(String)
pub fn get_optional_int(row: Row, col: String) -> Option(Int)
```

### `leafs/crypto` (Hashing, Argon2 Passwords, Tokens)
```gleam
pub fn sha256(data: String) -> String
pub fn hash_password(password: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool
pub fn random_token(prefix: String, length: Int) -> String
```

### `leafs/json` (JSON Encoding, Property Decoders & Value Decoders)
```gleam
pub type Json
pub type Value

pub fn string(val: String) -> Json
pub fn int(val: Int) -> Json
pub fn float(val: Float) -> Json
pub fn bool(val: Bool) -> Json
pub fn null() -> Json
pub fn object(fields: List(#(String, Json))) -> Json
pub fn array(items: List(Json)) -> Json
pub fn to_string(json: Json) -> String

pub fn parse(raw: String) -> Result(Value, String)
pub fn get_string(val: Value, key: String) -> Result(String, Nil)
pub fn get_int(val: Value, key: String) -> Result(Int, Nil)
pub fn get_float(val: Value, key: String) -> Result(Float, Nil)
pub fn get_bool(val: Value, key: String) -> Result(Bool, Nil)
pub fn get_object(val: Value, key: String) -> Result(Value, Nil)
pub fn get_list(val: Value, key: String) -> Result(List(Value), Nil)
pub fn get_optional_string(val: Value, key: String) -> Option(String)
pub fn get_optional_int(val: Value, key: String) -> Option(Int)

// Direct Value decoders (for list items or top-level arrays):
pub fn as_string(val: Value) -> Result(String, Nil)
pub fn as_int(val: Value) -> Result(Int, Nil)
pub fn as_float(val: Value) -> Result(Float, Nil)
pub fn as_bool(val: Value) -> Result(Bool, Nil)
pub fn as_list(val: Value) -> Result(List(Value), Nil)
```

### `leafs/ui` (Typed HTML + HTMX + Generic Shell)
```gleam
pub type Html
pub type Attribute

pub fn div(attrs: List(Attribute), children: List(Html)) -> Html
pub fn span(attrs: List(Attribute), children: List(Html)) -> Html
pub fn section(attrs: List(Attribute), children: List(Html)) -> Html
pub fn header(attrs: List(Attribute), children: List(Html)) -> Html
pub fn footer(attrs: List(Attribute), children: List(Html)) -> Html
pub fn nav(attrs: List(Attribute), children: List(Html)) -> Html
pub fn main_el(attrs: List(Attribute), children: List(Html)) -> Html
pub fn h1(attrs: List(Attribute), children: List(Html)) -> Html
pub fn h2(attrs: List(Attribute), children: List(Html)) -> Html
pub fn h3(attrs: List(Attribute), children: List(Html)) -> Html
pub fn p(attrs: List(Attribute), children: List(Html)) -> Html
pub fn pre(attrs: List(Attribute), children: List(Html)) -> Html
pub fn code(attrs: List(Attribute), children: List(Html)) -> Html
pub fn a(attrs: List(Attribute), children: List(Html)) -> Html
pub fn button(attrs: List(Attribute), children: List(Html)) -> Html
pub fn form(attrs: List(Attribute), children: List(Html)) -> Html
pub fn input(attrs: List(Attribute)) -> Html
pub fn textarea(attrs: List(Attribute), content: String) -> Html
pub fn select(attrs: List(Attribute), children: List(Html)) -> Html
pub fn option(attrs: List(Attribute), label_str: String) -> Html
pub fn label(attrs: List(Attribute), children: List(Html)) -> Html
pub fn ul(attrs: List(Attribute), children: List(Html)) -> Html
pub fn li(attrs: List(Attribute), children: List(Html)) -> Html
pub fn table(attrs: List(Attribute), children: List(Html)) -> Html
pub fn thead(attrs: List(Attribute), children: List(Html)) -> Html
pub fn tbody(attrs: List(Attribute), children: List(Html)) -> Html
pub fn tr(attrs: List(Attribute), children: List(Html)) -> Html
pub fn th(attrs: List(Attribute), children: List(Html)) -> Html
pub fn td(attrs: List(Attribute), children: List(Html)) -> Html
pub fn text(content: String) -> Html
pub fn raw(content: String) -> Html

pub fn class(classes: String) -> Attribute
pub fn id(id_str: String) -> Attribute
pub fn href(url: String) -> Attribute
pub fn action(url: String) -> Attribute
pub fn method(m: String) -> Attribute
pub fn attr_type(val: String) -> Attribute
pub fn name(val: String) -> Attribute
pub fn value(val: String) -> Attribute
pub fn placeholder(val: String) -> Attribute
pub fn attr(name: String, val: String) -> Attribute

pub fn hx_get(url: String) -> Attribute
pub fn hx_post(url: String) -> Attribute
pub fn hx_patch(url: String) -> Attribute
pub fn hx_delete(url: String) -> Attribute
pub fn hx_target(selector: String) -> Attribute
pub fn hx_swap(strategy: String) -> Attribute

pub fn render(node: Html) -> String
pub fn page_shell(
  title_str: String,
  brand: String,
  nav_links: List(#(String, String)),
  active_nav: String,
  content: Html,
) -> Html
```

---

## 4. Application Entrypoint & Verification Protocol

Every application in `apps/<name>/src/app/router.gleam` exports:
* `pub fn boot() -> fx.Effect(Result(Nil, String))` — Runs DDL schema migrations when the server or seeder starts.
* `pub fn seed() -> fx.Effect(String)` — Seeds local data and returns a summary string printed by `bun run seed`.
* `pub fn handle(req: http.Request) -> fx.Effect(http.Response)` — Main HTTP handler.

Every change must pass:
1. `bun run check` — Verifies framework lockfile, scans `src/app/` with a full-file tokenizer, extracts and compiles `AGENTS.md` code blocks, and runs `gleam build --warnings-as-errors`.
2. `bun run test` — Runs `framework/leafs` contract tests, app `gleam test`, and app `bun test` E2E tests.
