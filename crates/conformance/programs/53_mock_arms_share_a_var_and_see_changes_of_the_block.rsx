// expect tests: seen=[10, 11] after=12 total=2
use std/sql::{Sql, Error}
use std/env::{Env}

fn step() -> Result<Int, Error> !Sql, !Env {
    let _ = Env.get("HOME")
    Sql.execute("UPDATE t SET n = n + 1")
}

test "mock arms share the variables" {
    var counter = 0
    var total = 0
    var seen: List<Int> = []
    mock Sql {
        execute(_sql, _params) => {
            seen.push(counter)
            counter += 1
            total += 1
            Ok(1)
        }
    } in {
        counter = 10
        mock Env {
            get(_key) => {
                total += 0
                None
            }
        } in {
            let _ = step()
            let _ = step()
        }
    }
    println("seen=${seen} after=${counter} total=${total}")
}
