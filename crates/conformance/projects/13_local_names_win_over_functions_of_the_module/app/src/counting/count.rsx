use std/list

fn count(items: List<Int>) -> Int {
    items.len()
}

fn total(items: List<Int>) -> Int {
    items.sum()
}

fn next(n: Int) -> Int {
    n + 1
}

fn name(n: Int) -> String {
    match n {
        1 => "one",
        other => "${other}",
    }
}

fn first(pair: (Int, Int)) -> Int {
    let (count, _) = pair
    count
}

fn with_default(total: Int = 5) -> Int {
    total
}

pub fn report(items: List<Int>) -> String {
    let count = count(items)
    var total = 0
    for next in items {
        total += next
    }
    let shifted = for item in items {
        next(item)
    }
    let name = name(1)
    "${count} ${total} ${shifted} ${name} ${first((2, 9))} ${with_default()}"
}
