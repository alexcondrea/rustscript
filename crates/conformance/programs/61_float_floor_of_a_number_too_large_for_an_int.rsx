// expect error: `floor`: 36893488147419103000 does not fit into an `Int`
pub fn main() -> Int {
    let large = Float.from_int(9223372036854775807) * 4.0
    large.floor()
}
