// expect: pears,apples 8
use std/list

pub fn main() {
    var totals: Map<String, Int> = {}
    totals["pears"] = 5
    totals["apples"] = 3
    let names = for (name, _) in totals { name }
    var sum = 0
    for (_, total) in totals {
        sum += total
    }
    println("${names.join(",")} ${sum}")
}
