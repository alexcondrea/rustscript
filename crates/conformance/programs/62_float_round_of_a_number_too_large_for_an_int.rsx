// expect error: `round`: 36893488147419103000 does not fit into an `Int`
pub fn main() {
    let large = Float.from_int(9223372036854775807) * 4.0
    println("${large.round()}")
}
