// expect: 0.0000000000000000000000000000000000000000000000000000000000000000000000000001 0.00
pub fn main() -> String {
    let tiny = Decimal.parse("0.00000000000000000000000000000000000001") ?? 0d
    let product = tiny * tiny
    "${product} ${product.round(2)}"
}
