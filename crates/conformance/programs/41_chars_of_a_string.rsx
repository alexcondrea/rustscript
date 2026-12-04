// expect: 5 ["h", "é", "l", "l", "o"] [] H-É-L-L-O 1
use std/list
use std/text

pub fn main() {
    let letters = "héllo".chars()
    let shouted = for c in letters { c.to_upper() }
    println("${letters.len()} ${letters} ${"".chars()} ${shouted.join("-")} ${(letters[1] ?? "").len()}")
}
