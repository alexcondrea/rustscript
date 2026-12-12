// expect error: Decimal overflow in `/`
pub fn main() {
    let huge = Decimal.parse("99999999999999999999999999999999999999") ?? 0d
    let tiny = Decimal.parse("0.00000000000000000000000000000000000001") ?? 0d
    println("${tiny / huge}")
}
