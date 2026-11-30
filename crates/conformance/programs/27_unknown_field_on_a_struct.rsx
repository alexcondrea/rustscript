// expect error: struct `P` has no field `missing`
pub struct P { pub n: Int }
pub fn main() -> String {
    let a = P { n: 1 }
    "${a.missing}"
}
