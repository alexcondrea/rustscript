// expect: 19 119
use billing
use billing/tax

pub fn main() -> String {
    "${tax::rate()} ${billing::gross(100)}"
}
