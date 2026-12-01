use std/sql::{Sql, Error}

pub fn count() -> Result<Int, Error> !Sql {
    let found = Sql.query_optional<Int>(statement(), [])?
    Ok(found ?? 0)
}

fn statement() -> String {
    "SELECT COUNT(*) FROM invoice"
}

test "a test of a module calls its private functions" {
    assert_eq(statement(), "SELECT COUNT(*) FROM invoice")
}
