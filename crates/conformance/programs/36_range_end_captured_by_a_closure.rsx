// expect: [[], [0], [0, 1]]
pub fn main() {
    let offset = 0
    let rows = [0, 1, 2].map(fn(n) { for i in offset..n { i } })
    println("${rows}")
}
