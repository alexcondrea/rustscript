// expect: 0.0000000000000000000000000000000000000000000000000000000000000000000000000001 0.00
pub fn main() {
    let tiny = Decimal.parse("0.00000000000000000000000000000000000001") ?? 0d
    let product = tiny * tiny
    println("${product} ${product.round(2)}")
}
