// expect: éll|wörld||hé
use std/list
use std/text

pub fn main() {
    let text = "héllo wörld"
    let chars = text.chars()
    let middle = for i in 1..4 {
        chars[i] ?? ""
    }
    let tail = for i in 6..chars.len() {
        chars[i] ?? ""
    }
    let beyond = for i in 20..25 {
        chars[i] ?? ""
    }
    let head = for i in 0..2 {
        chars[i] ?? ""
    }
    println("${middle.join("")}|${tail.join("")}|${beyond.join("")}|${head.join("")}")
}
