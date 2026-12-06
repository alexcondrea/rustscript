// expect: true true false
pub fn main() {
    let a = {"a": 1, "b": 2}
    let b = {"b": 2, "a": 1}
    println("${a == b} ${[a] == [b]} ${[1, 2] == [2, 1]}")
}
