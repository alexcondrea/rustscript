// expect error: `split` requires `sep != ""`: the characters of a string are `text.chars()`
use std/text

fn pieces(text: String, separator: String) -> List<String> {
    text.split(separator)
}

pub fn main() {
    println("${pieces("abc", "").len()}")
}
