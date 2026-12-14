# SQL (`std/sql`)

Backed by bundled SQLite (`rusqlite`). Rows automatically decode into any `struct` by column name (with default values filled for omitted columns), and `params` accepts mixed scalar values (`Int`, `Float`, `Decimal`, `BigInt`, `Bool`, `String`, `Bytes`, `DateTime`, `Date`, `Duration`, `Zone`, an enum whose variants carry no data, `None`).

## Contract

<!-- ignore: the contract of std/sql, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/sql::{Sql, Error}

pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    // One statement; a trailing `;` or comment is fine. More than one is an `Err`.
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
    // Every statement in order, without parameters; stops at the first that fails,
    // and keeps the ones before it unless it runs inside `Sql.transaction`.
    fn execute_batch(sql: String) -> Result<(), Error>
    // Runs `body` in one transaction: `Ok` commits, `Err` or a runtime error rolls back.
    fn transaction<T>(body: fn() -> Result<T, Error>) -> Result<T, Error>
}
```

- **`Sql.execute` runs one statement.** SQL with a second one is an `Err` and runs nothing: `` `Sql.execute` runs one statement; run several with `Sql.execute_batch(sql)` ``.
- **A duplicate of a unique key is a `Conflict`.** A call that breaks a `UNIQUE` or `PRIMARY KEY` constraint is an `Err` of kind `ErrorKind::Conflict`, its message is `a row with the same unique key already exists`, without table or column names, so a handler of `Http.serve` that passes it on with `?` answers `409` with that text; the SQLite text, which names the table and column, goes to standard error (the server log under `rsc dev`). Every other error of `Sql` is `Internal`.
- **`Sql.execute_batch` runs a schema or a seed** of several statements. It takes no parameters; statements before one that fails stay done. It is not atomic on its own: for a migration that is all or nothing, wrap it in `Sql.transaction`.

## Parameters and Cells

How a parameter is stored and what a cell may hold for a field of each type:

| Type | Parameter is stored as | Cell read into the field |
|---|---|---|
| `Int` | INTEGER | INTEGER; TEXT of a whole number; REAL only when it is a whole number in range |
| `Float` | REAL | REAL, INTEGER, TEXT of a number |
| `Decimal` | TEXT (`"10.50"`) | TEXT or INTEGER, exactly; a REAL is an `Err` |
| `BigInt` | TEXT of the decimal digits (`"123456789012345678901234567890"`) | TEXT of a whole number or INTEGER; a REAL is an `Err` |
| `Bool` | INTEGER 0 or 1 | INTEGER 0 or 1; TEXT `"0"`, `"1"`, `"true"`, `"false"` in any case |
| `String` | TEXT | TEXT, INTEGER, REAL, BLOB |
| `Bytes` | BLOB | BLOB, TEXT |
| `DateTime` | TEXT, ISO 8601 UTC (`"2026-01-31T12:00:00Z"`; a fraction of a second, when there is one, always with nine digits: `"2026-01-31T12:00:00.250000000Z"`) | TEXT in ISO 8601 (an offset such as `+02:00` is converted to UTC, a time without a zone is read as UTC), INTEGER of Unix seconds |
| `Date` | TEXT `"2026-01-31"` | TEXT `YYYY-MM-DD` of a day that exists |
| `Duration` | INTEGER of nanoseconds, so `SUM` and `ORDER BY` work | INTEGER |
| `Zone` | TEXT, the IANA name (`"Europe/Berlin"`) | TEXT naming a zone, in any case |
| enum whose variants carry no data | TEXT, the variant name as written (`Status::Active` → `"Active"`) | TEXT equal to a variant name, in the same case |
| `None` | NULL | NULL into a `T?` field, or the default of a field that has one |

Any other cell is an `Err` that names the column and the value: `` column `flag` holds 2, which is not a `Bool`; store 0 or 1, or the text "true" or "false" ``.

`DateTime` cells sort as text in the order of time, with one exception inside a single second: a time without a fraction (`...:05Z`) sorts after one with a fraction (`...:05.250000000Z`). Store the times of a column with the same precision, or compare them after reading, when that second matters.

SQL and JSON hold such an enum the same way, as the variant name. An enum cell that names no variant is an `Err` that lists the variants: `` column `status`: `actv` is not a `Status` (Active, Archived) ``. An enum with a variant that carries data (`Circle(Float)`) is a compile error as a parameter and as the type of a row or of a field read from a row: store the data in columns of its own, or map it to an enum whose variants carry no data.

```rust
use std/sql::{Sql, Error}

pub enum Status { Active, Archived }

pub struct Project {
    pub id: Int,
    pub status: Status,
}

pub fn add_project(id: Int, status: Status) -> Result<Int, Error> !Sql {
    Sql.execute("INSERT INTO projects (id, status) VALUES (?, ?)", [id, status])
}

pub fn projects_with(status: Status) -> Result<List<Project>, Error> !Sql {
    Sql.query<Project>("SELECT id, status FROM projects WHERE status = ?", [status])
}
```

**A `Decimal` and a `BigInt` are TEXT in the database.** SQLite compares and sorts it as text, so `WHERE price > ?` and `ORDER BY price` are wrong as soon as the numbers differ in length (`"9.00" > "10.00"`). For amounts that SQL compares, sums or sorts, store whole cents as an `Int` instead (`price_cents INTEGER`) and build the `Decimal` in RustScript.

## Transactions

`Sql.transaction(body)` runs `body` in one transaction and answers what it answers:

- **`Ok(value)` commits** and the transaction is `Ok(value)`. A commit that fails is an `Err` with the SQLite message, and nothing is kept.
- **`Err(error)` rolls back** and the transaction is the same `Err(error)`. `?` in the body returns such an `Err`, so the first failing statement undoes the ones before it.
- **A runtime error in the body rolls back** and then stops the program as it would without the transaction.
- **Calls from elsewhere wait.** A program shares one connection between all requests of `Http.serve` and all `concurrent` tasks: while a body runs, the `Sql` calls of other requests wait until it has committed or rolled back. The `concurrent` tasks the body starts are part of the transaction.
- **One at a time.** `Sql.transaction` inside a body is an `Err` (`` `Sql.transaction` is already open; call the inner work directly ``) and leaves the open one as it is.
- Do not issue `BEGIN`/`COMMIT` through `Sql.execute` or `Sql.execute_batch`; that is what `Sql.transaction` is for.

```rust
use std/sql::{Sql, Error}

pub fn add_degree_with_label(code: String, label: String) -> Result<Int, Error> !Sql {
    Sql.transaction(fn() {
        Sql.execute("INSERT INTO degrees (code) VALUES (?)", [code])?
        let ids = Sql.query<Int>("SELECT last_insert_rowid()")?
        let id = ids[0] ?? 0
        Sql.execute("INSERT INTO degree_labels (degree_id, label) VALUES (?, ?)", [id, label])?
        Ok(id)
    })
}
```

When the second insert fails, the degree is not kept either.

## Example

```rust
use std/sql::{Sql, Error}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub active: Bool = true,
}

pub fn migrate() -> Result<(), Error> !Sql {
    let _ = Sql.execute("""
        CREATE TABLE IF NOT EXISTS degrees (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL UNIQUE,
            active INTEGER NOT NULL DEFAULT 1
        )
    """)?
    Ok(())
}

pub fn find_degree(code: String) -> Result<Degree?, Error> !Sql {
    Sql.query_optional<Degree>(
        "SELECT id, code, active FROM degrees WHERE code = ?",
        [code],
    )
}
```

## Database Path Configuration

- `rsc dev --db ./app.db` or `RSC_DATABASE_URL=./app.db` for persistent SQLite storage; `./app.db` is the default of `rsc dev` and of a built executable, which reads `RSC_DATABASE_URL` only; `rsc run` reads `RSC_DATABASE_URL` only.
- `rsc dev --db :memory:` for an in-memory database that is gone when the program stops, and when `rsc dev` runs it again after a change; `rsc run` uses one when `RSC_DATABASE_URL` is not set, a built executable when `RSC_DATABASE_URL=:memory:`.
- `rsc test` opens no database for the code under test: a test that calls a function with `!Sql` mocks `Sql` (see [Capabilities & Deterministic Testing](../language/capabilities-testing.md)), and an unmocked `Sql` call in a test is a compile error.
