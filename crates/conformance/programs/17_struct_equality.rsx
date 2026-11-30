// expect: true false
pub struct P { pub n: Int }
pub fn main() -> String {
    "${P { n: 1 } == P { n: 1 }} ${P { n: 1 } == P { n: 2 }}"
}
