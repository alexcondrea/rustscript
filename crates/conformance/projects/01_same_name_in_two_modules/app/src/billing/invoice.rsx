use std/list

struct Row {
    amount: Int,
}

pub fn total(amounts: List<Int>) -> Int {
    let rows = for amount in amounts {
        Row { amount: amount }
    }
    let row_amounts = for row in rows {
        row.amount
    }
    row_amounts.sum() + fee()
}

fn fee() -> Int {
    1
}
