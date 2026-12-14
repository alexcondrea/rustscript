// expect: true false
pub struct P { pub n: Int }
pub fn main() {
    println("${P { n: 1 } == P { n: 1 }} ${P { n: 1 } == P { n: 2 }}")
}
