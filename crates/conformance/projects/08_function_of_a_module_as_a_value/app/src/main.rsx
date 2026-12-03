// expect: [2, 4, 6] 10 8
use maths

fn apply(change: fn(Int) -> Int, value: Int) -> Int {
    change(value)
}

pub fn main() {
    let double = maths::double
    println("${[1, 2, 3].map(maths::double)} ${apply(double, 5)} ${apply(maths::double, 4)}")
}
