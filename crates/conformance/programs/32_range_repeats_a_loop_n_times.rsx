// expect: 0 1 2 3 | 6
pub fn main() -> String {
    var total = 0
    var seen: List<String> = []
    for i in 0..4 {
        total += i
        seen.push("${i}")
    }
    "${seen.join(" ")} | ${total}"
}
