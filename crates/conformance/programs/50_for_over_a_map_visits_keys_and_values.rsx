// expect: pears=5,apples=3 8 ["pears: 5", "apples: 3"]
use std/list

pub fn main() {
    var totals: Map<String, Int> = {}
    totals["pears"] = 5
    totals["apples"] = 3
    var seen: List<String> = []
    var sum = 0
    for (name, total) in totals {
        seen.push("${name}=${total}")
        sum += total
    }
    let lines = for (name, total) in totals { "${name}: ${total}" }
    println("${seen.join(",")} ${sum} ${lines}")
}
