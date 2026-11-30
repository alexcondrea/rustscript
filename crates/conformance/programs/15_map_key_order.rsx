// expect: b,a
pub fn main() -> String {
    var m: Map<String, Int> = {}
    m["b"] = 1
    m["a"] = 2
    "${m.keys().join(",")}"
}
