// expect: pears,apples 8
pub fn main() -> String {
    var totals: Map<String, Int> = {}
    totals["pears"] = 5
    totals["apples"] = 3
    let names = for (name, _) in totals { name }
    var sum = 0
    for (_, total) in totals {
        sum += total
    }
    "${names.join(",")} ${sum}"
}
