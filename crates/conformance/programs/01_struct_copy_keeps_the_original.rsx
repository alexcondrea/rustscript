// expect: 1 2
pub struct P { pub n: Int }
pub fn main() {
    let a = P { n: 1 }
    var b = a
    b.n = 2
    println("${a.n} ${b.n}")
}
