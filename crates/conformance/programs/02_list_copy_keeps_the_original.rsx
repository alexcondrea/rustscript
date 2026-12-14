// expect: 2 3
pub fn main() {
    let a = [1, 2]
    var b = a
    b.push(3)
    println("${a.len()} ${b.len()}")
}
