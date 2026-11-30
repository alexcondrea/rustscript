// expect: -1 7 -1
pub fn main() -> String {
    "${Int.parse("99999999999999999999") ?? -1} ${Int.parse(" 7") ?? -1} ${Int.parse("7.5") ?? -1}"
}
