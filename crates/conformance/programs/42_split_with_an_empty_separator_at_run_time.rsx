// expect error: `split` needs a separator that is not empty: the characters of a string are `.chars()`
use std/text

fn pieces(text: String, separator: String) -> List<String> {
    text.split(separator)
}

pub fn main() {
    println("${pieces("abc", "").len()}")
}
