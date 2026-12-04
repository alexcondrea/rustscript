// expect: [0, 2, 4] | [0, 1] | 3 | [2, 3, 4]
pub fn main() {
    let items = ["a", "b"]
    let doubled = for i in 0..3 {
        i * 2
    }
    let indexes = 0..items.len()
    let from_two: List<Int> = for i in 2..5 { i }
    println("${doubled} | ${indexes} | ${(0..3).len()} | ${from_two}")
}
