# SQL (`std/sql`)

Backed by bundled SQLite (`rusqlite`). Rows automatically decode into any `struct` by column name (with default values filled for omitted columns), and `params` accepts mixed scalar values (`Int`, `Float`, `Decimal`, `Bool`, `String`, `Bytes`, `None`).

## Contract

<!-- ignore: the contract of std/sql, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/sql::{Sql, Error}

pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
}
```

Transactions are not available yet. Do not issue `BEGIN`/`COMMIT` through `Sql.execute`: `rsc dev` shares one connection between all requests, so statements of other requests would land inside the transaction.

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
- `rsc dev --db :memory:` or `rsc test` for isolated in-memory databases.
