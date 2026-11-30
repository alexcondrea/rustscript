// expect: none
pub struct P { pub name: String }
pub fn main() -> String {
    let nobody: P? = None
    nobody?.name ?? "none"
}
