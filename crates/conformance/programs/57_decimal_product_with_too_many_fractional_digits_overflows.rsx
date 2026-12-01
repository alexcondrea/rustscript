// expect error: Decimal overflow in `*`
pub fn main() -> String {
    let tiny = Decimal.parse("0.00000000000000000000000000000000000001") ?? 0d
    let fourth = tiny * tiny * tiny * tiny
    "${fourth * fourth}"
}
