// expect error: `round` needs a number of fractional digits from 0 to 18, found -1
fn rounded(amount: Decimal, places: Int) -> Decimal {
    amount.round(places)
}

pub fn main() {
    println("${rounded(1.5d, 0 - 1)}")
}
