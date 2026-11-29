# Quickstart

Create a new RustScript project, run it, test it, and bundle a standalone binary in under a minute.

## 1. Initialize a Project

```bash
rsc init my-app
cd my-app
```

This creates:
- `rsc.toml` — package manifest (`kind = "app"`)
- `src/main.rsx` — starter entry point

## 2. Write an App with Inline Tests

Replace `src/main.rsx` with a small HTTP + SQL service:

```rust
use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}

pub struct Task {
    pub id: Int,
    pub title: String,
    pub done: Bool = false,
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["tasks"]) => {
            let rows = Sql.query<Task>("SELECT id, title, done FROM tasks ORDER BY id")?
            Ok(Http.json(rows))
        }
        (Method::Get, ["tasks", raw_id]) => {
            let Some(id) = Int.parse(raw_id) else {
                return Ok(Http.bad_request("invalid task id"))
            }
            let Some(task) = Sql.query_optional<Task>(
                "SELECT id, title, done FROM tasks WHERE id = ?",
                [id],
            )? else {
                return Ok(Http.not_found("task not found"))
            }
            Ok(Http.json(task))
        }
        _ => Ok(Http.not_found()),
    }
}

test "GET /tasks/:id returns 200 and 404 deterministically" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] {
                Ok(Some(Task { id: 1, title: "Ship v0.3", done: true }))
            } else {
                Ok(None)
            }
        }
    } in {
        assert_eq(routes(Request.get("/tasks/1"))?.status, 200)
        assert_eq(routes(Request.get("/tasks/99"))?.status, 404)
    }
}
```

## 3. Typecheck, Format & Test

```bash
rsc check         # Typecheck + verify !Capabilities without executing
rsc fmt           # Format all .rsx files in canonical zero-config style
rsc test          # Run inline `test "..."` blocks (<10ms)
```

## 4. Run the Dev Server

```bash
rsc dev --port 3000 --db ./app.db
```

`rsc dev` starts a live-reloading Tokio HTTP server and automatically emits `.rsc/types.d.ts` for your `pub struct` and `pub enum` definitions.

## 5. Build a Standalone Binary

```bash
rsc build -o ./my-app
./my-app
```

`rsc build` bundles your `.rsx` app, pure packages, and prebuilt native Leafs into a single self-contained native executable.
