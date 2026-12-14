// expect: Some(1) Some(5) [[0, 0], [0, 7]]
pub struct C { pub n: Int }
pub fn main() {
    var a = [C { n: 1 }]
    let b = a
    a[0].n = 5
    var grid = [[0, 0], [0, 0]]
    grid[1][1] = 7
    println("${b[0]?.n} ${a[0]?.n} ${grid}")
}
