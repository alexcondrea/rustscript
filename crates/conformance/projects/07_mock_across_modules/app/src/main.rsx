// expect: 2 SELECT COUNT(*) FROM invoice
// tests: 2
use std/sql::{Sql, Error}
use store

pub fn main() {
    var asked = ""
    let counted = mock Sql {
        query_optional(sql, _params) => {
            asked = sql
            Ok(Some(2))
        }
    } in {
        store::count()
    }
    let text = match counted {
        Ok(count) => "${count} ${asked}",
        Err(error) => error.message,
    }
    println(text)
}

test "a mock reaches the capability call of another module" {
    let counted = mock Sql {
        query_optional(_sql, _params) => Ok(Some(7))
    } in {
        store::count()
    }
    assert_eq(counted, Ok(7))
}
