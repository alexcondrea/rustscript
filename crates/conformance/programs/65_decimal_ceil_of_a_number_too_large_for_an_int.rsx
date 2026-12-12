// expect error: `ceil`: 9223372036854775807.5 does not fit into an `Int`
pub fn main() {
    let large = 9223372036854775807.5d
    println("${large.ceil()}")
}
