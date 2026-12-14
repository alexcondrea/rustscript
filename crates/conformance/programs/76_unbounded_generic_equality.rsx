// expect error: `T` may not be comparable
fn eq<T>(a: T, b: T) -> Bool {
    a == b
}

pub fn main() {
    println("${eq(1, 1)}")
}
