// expect: missing required field `status` on struct `Invoice` | field `status`: `Lost` is not a `Status` (Open, Paid) | SQL result missing column `status` for `Invoice`
use std/json::{Json}
use std/sql::{Sql, Error}
use billing::{Invoice}

fn from_json(raw: String) -> String {
    match json::decode<Invoice>(raw) {
        Ok(invoice) => "${invoice}",
        Err(problem) => problem.message,
    }
}

fn from_sql() -> String !Sql {
    match Sql.query<Invoice>("SELECT 1 AS id", []) {
        Ok(invoices) => "${invoices}",
        Err(error) => error.message,
    }
}

pub fn main() !Sql {
    let missing = from_json("{\"id\":1}")
    let variant = from_json("{\"id\":1,\"status\":\"Lost\"}")
    println("${missing} | ${variant} | ${from_sql()}")
}
