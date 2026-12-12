// expect error: key "a" is not in the map
pub fn main() {
    var m: Map<String, List<Int>> = {}
    m["a"][0] = 1
    println("${m}")
}
