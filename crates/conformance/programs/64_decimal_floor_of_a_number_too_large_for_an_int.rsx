// expect error: `floor`: 99999999999999999999.5 does not fit into an `Int`
pub fn main() {
    let large = 99999999999999999999.5d
    println("${large.floor()}")
}
