// expect error: `Int.from_float`: 36893488147419103000 does not fit into an `Int`
pub fn main() {
    println("${Int.from_float(9223372036854775807.0 * 4.0)}")
}
