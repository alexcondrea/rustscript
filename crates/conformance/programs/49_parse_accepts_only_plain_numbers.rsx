// expect: [Some(7), Some(-7), Some(7), None, None, None, None, None, None, None] [Some(5), Some(-1.50), Some(0.10), None, None, None, None, None, None, None] [Some(1.5), Some(-2), None, None, None, None, None, None]
pub fn main() {
    let ints = for text in ["7", "-7", "007", " 7", "7 ", "+7", "1_000", "7.0", "-", ""] {
        Int.parse(text)
    }
    let decimal_texts = ["5", "-1.50", "0.10", "5d", "+1.5", "1.", ".5", " 5 ", "-.5", "1.2.3"]
    let decimals = for text in decimal_texts {
        Decimal.parse(text)
    }
    let floats = for text in ["1.5", "-2", "1e3", "inf", "NaN", " 1.5", ".5", "5."] {
        Float.parse(text)
    }
    println("${ints} ${decimals} ${floats}")
}
