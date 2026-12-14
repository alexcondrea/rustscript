// expect: [Invoice { id: 1, amount: 10 }, Invoice { id: 2, amount: 5 }] 15
use std/sql::{Sql, Error}
use billing::{Invoice}

pub fn main() -> Result<(), Error> !Sql {
    Sql.execute("CREATE TABLE invoice (id INTEGER PRIMARY KEY, amount INTEGER NOT NULL)")?
    Sql.execute("INSERT INTO invoice (id, amount) VALUES (1, 10), (2, 5)")?
    let invoices = Sql.query<Invoice>("SELECT id, amount FROM invoice ORDER BY id", [])?
    println("${invoices} ${billing::total()?}")
    Ok(())
}
