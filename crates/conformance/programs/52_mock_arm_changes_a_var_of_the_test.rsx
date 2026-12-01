// expect: 2 ["DELETE FROM a", "DELETE FROM b"] 2 ["DELETE FROM a", "DELETE FROM b"]
use std/sql::{Sql, Error}

fn purge() -> Result<Int, Error> !Sql {
    let first = Sql.execute("DELETE FROM a")?
    let second = Sql.execute("DELETE FROM b")?
    Ok(first + second)
}

pub fn main() -> String {
    var calls = 0
    var statements: List<String> = []
    let inside = mock Sql {
        execute(sql, _params) => {
            calls += 1
            statements.push(sql)
            Ok(1)
        }
    } in {
        let _ = purge()
        "${calls} ${statements}"
    }
    "${inside} ${calls} ${statements}"
}
