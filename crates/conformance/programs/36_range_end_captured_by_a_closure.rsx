// expect: [[], [0], [0, 1]]
pub fn main() {
    let offset = 0
    let rows = for n in [0, 1, 2] {
        for i in offset..n {
            i
        }
    }
    println("${rows}")
}
