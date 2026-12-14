// expect: none
pub struct P { pub name: String }
pub fn main() {
    let nobody: P? = None
    println(nobody?.name ?? "none")
}
