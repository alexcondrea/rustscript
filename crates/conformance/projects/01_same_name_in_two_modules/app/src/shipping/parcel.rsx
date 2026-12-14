use std/list

struct Row {
    weight: Int,
}

pub fn total(weights: List<Int>) -> Int {
    let rows = for weight in weights {
        Row { weight: weight }
    }
    let row_weights = for row in rows {
        row.weight
    }
    row_weights.sum() * fee()
}

fn fee() -> Int {
    2
}
