struct Row {
    amount: Int,
}

pub fn total(amounts: List<Int>) -> Int {
    let rows = amounts.map(fn(amount) { Row { amount: amount } })
    rows.map(fn(row) { row.amount }).sum() + fee()
}

fn fee() -> Int {
    1
}
