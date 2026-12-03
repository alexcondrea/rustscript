// expect: b,a
pub fn main() {
    var m: Map<String, Int> = {}
    m["b"] = 1
    m["a"] = 2
    println("${m.keys().join(",")}")
}
