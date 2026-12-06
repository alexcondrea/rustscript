// expect: 2 SELECT COUNT(*) FROM invoice
// tests: 3
use std/sql::{Sql, Error}
use store

pub fn main() {
    println("2 SELECT COUNT(*) FROM invoice")
}

test "a mock reaches the capability call of another module" {
    let counted = mock Sql {
        query_optional(_sql, _params) => Ok(Some(7))
    } in {
        store::count()
    }
    assert_eq(counted, Ok(7))
}

test "a handler sees the statement of another module" {
    var asked = ""
    let counted = mock Sql {
        query_optional(sql, _params) => {
            asked = sql
            Ok(Some(2))
        }
    } in {
        store::count()
    }
    assert_eq(counted, Ok(2))
    assert_eq(asked, "SELECT COUNT(*) FROM invoice")
}
