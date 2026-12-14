// expect: 0 1 2 3 | 6
use std/list

pub fn main() {
    var total = 0
    var seen: List<String> = []
    for i in 0..4 {
        total += i
        seen.push("${i}")
    }
    println("${seen.join(" ")} | ${total}")
}
