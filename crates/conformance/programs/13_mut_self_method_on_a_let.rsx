// expect error: cannot mutate immutable binding `a`
pub struct P { pub n: Int }
impl P {
    pub fn bump(mut self) { self.n += 1 }
}
pub fn main() -> String {
    let a = P { n: 1 }
    a.bump()
    "${a.n}"
}
