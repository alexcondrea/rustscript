// expect: 5 HÉLLO
pub fn main() -> String {
    "${"héllo".len()} ${"héllo".to_upper()}"
}
