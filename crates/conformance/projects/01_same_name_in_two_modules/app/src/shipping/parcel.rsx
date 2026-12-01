struct Row {
    weight: Int,
}

pub fn total(weights: List<Int>) -> Int {
    let rows = weights.map(fn(weight) { Row { weight: weight } })
    rows.map(fn(row) { row.weight }).sum() * fee()
}

fn fee() -> Int {
    2
}
