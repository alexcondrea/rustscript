// expect error: Decimal overflow in `*`
pub fn main() {
    let tiny = Decimal.parse("0.00000000000000000000000000000000000001") ?? 0d
    let fourth = tiny * tiny * tiny * tiny
    println("${fourth * fourth}")
}
