// expect: [0, 2, 4] | [0, 1] | 3 | [2, 3, 4]
pub fn main() -> String {
    let items = ["a", "b"]
    let doubled = (0..3).map(fn(i) { i * 2 })
    let indexes = 0..items.len()
    let from_two: List<Int> = for i in 2..5 { i }
    "${doubled} | ${indexes} | ${(0..3).len()} | ${from_two}"
}
