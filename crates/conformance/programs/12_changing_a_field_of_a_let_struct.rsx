// expect error: cannot mutate immutable binding `a`
pub struct P { pub n: Int }
pub fn main() -> String {
    let a = P { n: 1 }
    a.n = 2
    "${a.n}"
}
