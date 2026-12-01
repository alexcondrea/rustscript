// expect: 16 6 3
use billing
use shipping

fn total() -> Int {
    3
}

pub fn main() -> String {
    "${billing::total([10, 5])} ${shipping::total([1, 2])} ${total()}"
}
