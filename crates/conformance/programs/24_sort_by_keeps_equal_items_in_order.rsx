// expect: a1 a2 b1
use std/list

pub struct Row { pub key: String, pub tag: String }
pub fn main() {
    let rows = [Row { key: "b", tag: "b1" }, Row { key: "a", tag: "a1" }, Row { key: "a", tag: "a2" }]
    let sorted = rows.sort_by_key(fn(row) { row.key })
    let tags = for row in sorted {
        row.tag
    }
    println(tags.join(" "))
}
