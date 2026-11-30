// expect error: closure cannot change `count`, which belongs to the enclosing function; closures capture values
pub fn main() -> String {
    var count = 0
    let increment = fn() { count += 1 }
    increment()
    increment()
    "${count}"
}
