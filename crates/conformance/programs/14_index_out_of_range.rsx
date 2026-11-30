// expect: -1 -1
pub fn main() -> String {
    let xs = [1]
    "${xs[5] ?? -1} ${xs[-1] ?? -1}"
}
