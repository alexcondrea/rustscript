// expect: b,a
use std/map
use std/list

pub fn main() {
    var m: Map<String, Int> = {}
    m["b"] = 1
    m["a"] = 2
    println("${m.keys().join(",")}")
}
