use std/sql::{Sql, Error}

pub struct Invoice {
    pub id: Int,
    pub amount: Int,
}

struct Total {
    total: Int,
}

pub fn total() -> Result<Int, Error> !Sql {
    let rows = Sql.query<Total>("SELECT SUM(amount) AS total FROM invoice", [])?
    let Some(row) = rows[0] else {
        return Ok(0)
    }
    Ok(row.total)
}
