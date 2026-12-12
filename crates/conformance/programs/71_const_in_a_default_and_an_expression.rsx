// expect: 20 21 ["a", "b"]
const MAX: Int = 10
const LIMIT: Int = MAX * 2 + 1
const NAMES: List<String> = ["a", "b"]

fn capped(n: Int, cap: Int = MAX) -> Int {
    if n > cap { cap } else { n }
}

pub fn main() {
    println("${capped(15) + MAX} ${LIMIT} ${NAMES}")
}
