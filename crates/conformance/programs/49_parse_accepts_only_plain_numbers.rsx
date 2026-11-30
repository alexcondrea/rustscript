// expect: [Some(7), Some(-7), Some(7), None, None, None, None, None, None, None] [Some(5), Some(-1.50), Some(0.10), None, None, None, None, None, None, None] [Some(1.5), Some(-2), None, None, None, None, None, None]
pub fn main() -> String {
    let ints = ["7", "-7", "007", " 7", "7 ", "+7", "1_000", "7.0", "-", ""].map(fn(text) { Int.parse(text) })
    let decimals = ["5", "-1.50", "0.10", "5d", "+1.5", "1.", ".5", " 5 ", "-.5", "1.2.3"].map(fn(text) { Decimal.parse(text) })
    let floats = ["1.5", "-2", "1e3", "inf", "NaN", " 1.5", ".5", "5."].map(fn(text) { Float.parse(text) })
    "${ints} ${decimals} ${floats}"
}
