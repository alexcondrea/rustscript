// expect: 8 true
fn max<T: Ordered>(a: T, b: T) -> T {
    if a > b { a } else { b }
}

fn has<T: Equatable>(items: List<T>, x: T) -> Bool {
    for item in items {
        if item == x {
            return true
        }
    }
    false
}

pub fn main() {
    println("${max(3, 8)} ${has(["a", "b"], "b")}")
}
