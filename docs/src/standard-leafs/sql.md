# SQL (`std/sql`)

Backed by bundled SQLite (`rusqlite`). Rows automatically decode into any `struct` by column name (with default values filled for omitted columns), and `params` accepts mixed scalar values (`Int`, `Float`, `Decimal`, `Bool`, `String`, `Bytes`, `DateTime`, `None`).

## Contract

<!-- ignore: the contract of std/sql, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/sql::{Sql, Error}

pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    // One statement; a trailing `;` or comment is fine. More than one is an `Err`.
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
    // Every statement in order, without parameters; stops at the first that fails.
    fn execute_batch(sql: String) -> Result<(), Error>
}
```

- **`Sql.execute` runs one statement.** SQL with a second one is an `Err` and runs nothing: `` `Sql.execute` runs one statement; run several with `Sql.execute_batch(sql)` ``.
- **`Sql.execute_batch` runs a schema or a seed** of several statements. It takes no parameters; statements before one that fails stay done.

## Parameters and Cells

How a parameter is stored and what a cell may hold for a field of each type:

| Type | Parameter is stored as | Cell read into the field |
|---|---|---|
| `Int` | INTEGER | INTEGER; TEXT of a whole number; REAL only when it is a whole number in range |
| `Float` | REAL | REAL, INTEGER, TEXT of a number |
| `Decimal` | TEXT (`"10.50"`) | TEXT or INTEGER, exactly; a REAL is an `Err` |
| `Bool` | INTEGER 0 or 1 | INTEGER 0 or 1; TEXT `"0"`, `"1"`, `"true"`, `"false"` in any case |
| `String` | TEXT | TEXT, INTEGER, REAL, BLOB |
| `Bytes` | BLOB | BLOB, TEXT |
| `DateTime` | TEXT, ISO 8601 UTC (`"2026-01-31T12:00:00Z"`) | TEXT in ISO 8601, INTEGER of Unix seconds |
| `None` | NULL | NULL into a `T?` field, or the default of a field that has one |

Any other cell is an `Err` that names the column and the value: `` column `flag` holds 2, which is not a `Bool`; store 0 or 1, or the text "true" or "false" ``.

**A `Decimal` is TEXT in the database.** SQLite compares and sorts it as text, so `WHERE price > ?` and `ORDER BY price` are wrong as soon as the numbers differ in length (`"9.00" > "10.00"`). For amounts that SQL compares, sums or sorts, store whole cents as an `Int` instead (`price_cents INTEGER`) and build the `Decimal` in RustScript.

Transactions are not available yet. Do not issue `BEGIN`/`COMMIT` through `Sql.execute` or `Sql.execute_batch`: `rsc dev` shares one connection between all requests, so statements of other requests would land inside the transaction.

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

- `rsc dev --db ./app.db` or `RSC_DATABASE_URL=./app.db` for persistent SQLite storage.
- `rsc dev --db :memory:` for an in-memory database that is gone when the server stops.
- `rsc test` opens no database for the code under test: a test that calls a function with `!Sql` mocks `Sql` (see [Capabilities & Deterministic Testing](../language/capabilities-testing.md)), and an unmocked `Sql` call in a test is a compile error.
