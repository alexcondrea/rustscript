// expect: 5 ["h", "é", "l", "l", "o"] [] H-É-L-L-O 1
pub fn main() -> String {
    let letters = "héllo".chars()
    let shouted = for c in letters { c.to_upper() }
    "${letters.len()} ${letters} ${"".chars()} ${shouted.join("-")} ${(letters[1] ?? "").len()}"
}
