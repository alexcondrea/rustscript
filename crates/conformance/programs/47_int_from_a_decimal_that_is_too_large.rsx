// expect error: `Int.from_decimal`: 99999999999999999999.5 does not fit into an `Int`
pub fn main() -> Int {
    Int.from_decimal(99999999999999999999.5d)
}
