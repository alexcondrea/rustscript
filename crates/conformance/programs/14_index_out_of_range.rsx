// expect: -1 -1
pub fn main() {
    let xs = [1]
    println("${xs[5] ?? -1} ${xs[-1] ?? -1}")
}
