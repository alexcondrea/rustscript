// expect: 19 -19 0 2 -2 1.5 0.30000000000000004 20 Some(2.5)
pub fn main() -> String {
    let price = 19.99d
    let below_zero = 0d - 19.99d
    let third = Float.from_int(3) / 2.0
    let sum = Float.from_decimal(0.1d) + 0.2
    "${Int.from_decimal(price)} ${Int.from_decimal(below_zero)} ${Int.from_decimal(0.9d)} ${Int.from_float(2.9)} ${Int.from_float(0.0 - 2.9)} ${third} ${sum} ${Int.from_decimal(price.round(0))} ${Decimal.parse("${2.5}")}"
}
