# LLM-Native Language & Architecture Benchmark (`llm-lang-bench`)

Welcome to the **LLM-Native Language & Architecture Benchmark** repository.

This project designs and benchmarks an **LLM-native application architecture** pairing a minimal, pure functional language (**Gleam**) with modular capability packages (**Leafs**), using **Fitboard** as our primary end-to-end benchmark application.

---

## 1. Core Thesis & The Architectural Inversion

> **Pure Gleam for 100% of application logic + Leafs as isolated capability contracts.**

* **Layer 1: `src/app/*.gleam` (Application Domain)**: 100% of the business logic, HTTP routing, request validation, matching algorithms, OpenAPI document synthesis, and UI view trees. `@external` is strictly **forbidden**.
* **Layer 2: `src/leafs/*` (The Leafs Platform)**: Quarantined capability contracts wrapping OS/runtime primitives.
* **Layer 3: Target Runtime**: Bun (`target = "javascript"`, `runtime = "bun"`).

---

## 2. The 150-Line Rosetta Stone (Gleam Syntax Primer)

Gleam has only 6 core syntactic constructs:

```gleam
// 1. TYPES & ADTs (No null, no exceptions, no classes)
pub type Priority { Low Medium High }
pub type Task { Task(id: String, title: String, priority: Priority) }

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

// 6. USE (Monadic unwrapping for Result and Option)
pub fn parse_input(raw: String) -> Result(Task, String) {
  use json <- result.try(json.parse(raw))
  use title <- result.try(json.get_string(json, "title"))
  Ok(create_task(title))
}
```

---

## 3. The Framework Leafs Reference

All I/O in `src/app/` is conducted exclusively through these 5 typed Leafs:

### `leafs/http`
```gleam
pub type Method { Get Post Patch Put Delete Options Head Other(String) }
pub type Request { Request(method: Method, path: String, path_segments: List(String), headers: List(#(String, String)), query: List(#(String, String)), body: String) }
pub type Response { Response(status: Int, headers: List(#(String, String)), body: String) }

pub fn text(status: Int, body: String) -> Response
pub fn json(status: Int, body: String) -> Response
pub fn html(status: Int, body: String) -> Response
pub fn redirect(to: String) -> Response
pub fn set_header(res: Response, key: String, val: String) -> Response
pub fn get_header(req: Request, key: String) -> Result(String, Nil)
pub fn get_query(req: Request, key: String) -> Result(String, Nil)
pub fn get_bearer_token(req: Request) -> Result(String, Nil)

// Sub-millisecond unit test builders
pub fn test_get(path: String) -> Request
pub fn test_post(path: String, body: String) -> Request
pub fn test_patch(path: String, body: String) -> Request
pub fn test_with_bearer(req: Request, token: String) -> Request
```

### `leafs/sql`
```gleam
pub type Db
pub type Row
pub type SqlVal { Text(String) Int(Int) Float(Float) Bool(Bool) Null }

pub fn open(path: String) -> Db
pub fn exec(db: Db, sql: String) -> Result(Int, String)
pub fn run(db: Db, sql: String, params: List(SqlVal)) -> Result(Int, String)
pub fn query(db: Db, sql: String, params: List(SqlVal)) -> Result(List(Row), String)

pub fn get_string(row: Row, col: String) -> Result(String, Nil)
pub fn get_int(row: Row, col: String) -> Result(Int, Nil)
pub fn get_float(row: Row, col: String) -> Result(Float, Nil)
pub fn get_bool(row: Row, col: String) -> Result(Bool, Nil)
pub fn get_optional_string(row: Row, col: String) -> Option(String)
pub fn get_optional_int(row: Row, col: String) -> Option(Int)
```

### `leafs/crypto`
```gleam
pub fn sha256(data: String) -> String
pub fn hash_password(password: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool
pub fn random_token(prefix: String, length: Int) -> String
```

### `leafs/json`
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
pub fn get_bool(val: Value, key: String) -> Result(Bool, Nil)
pub fn get_list(val: Value, key: String) -> Result(List(Value), Nil)
pub fn get_optional_string(val: Value, key: String) -> Option(String)
```

### `leafs/ui`
```gleam
pub type Html
pub type Attribute

pub fn div(attrs: List(Attribute), children: List(Html)) -> Html
pub fn p, h1, h2, h3, a, button, form, input, label, ul, li, table, tr, th, td
pub fn text(content: String) -> Html
pub fn raw(content: String) -> Html

pub fn class(classes: String) -> Attribute
pub fn id, href, attr_type, name, value, placeholder, attr
pub fn hx_get, hx_post, hx_patch, hx_target, hx_swap

pub fn render(node: Html) -> String
pub fn page_shell(title: String, active_nav: String, content: Html) -> Html
```

---

## 4. Verification Protocol

Any proposed code change must pass:
1. `bun run check` (runs purity gatekeeper + `gleam build` with zero warnings).
2. `bun test` or `gleam test` (all unit and E2E tests pass).
