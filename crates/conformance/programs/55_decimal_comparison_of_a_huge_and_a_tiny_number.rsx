// expect: true false true false true
pub fn main() -> String {
    let huge = Decimal.parse("99999999999999999999999999999999999999") ?? 0d
    let tiny = Decimal.parse("0.00000000000000000000000000000000000001") ?? 0d
    let zero = 0d
    "${huge > tiny} ${huge < tiny} ${0d - huge < tiny} ${huge == tiny} ${zero < tiny}"
}
