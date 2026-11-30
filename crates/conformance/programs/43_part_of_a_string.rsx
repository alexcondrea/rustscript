// expect: éll|wörld||hé
pub fn main() -> String {
    let text = "héllo wörld"
    let chars = text.chars()
    let middle = (1..4).map(fn(i) { chars[i] ?? "" }).join("")
    let tail = (6..chars.len()).map(fn(i) { chars[i] ?? "" }).join("")
    let beyond = (20..25).map(fn(i) { chars[i] ?? "" }).join("")
    let head = (0..2).map(fn(i) { chars[i] ?? "" }).join("")
    "${middle}|${tail}|${beyond}|${head}"
}
