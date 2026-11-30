// expect: 2 3
pub fn main() -> String {
    let a = [1, 2]
    var b = a
    b.push(3)
    "${a.len()} ${b.len()}"
}
