// expect error: call depth exceeded 1000 nested calls in `depth`; turn the recursion into a `for` loop or `.fold(...)`
fn depth(n: Int) -> Int {
    if n == 0 { 0 } else { 1 + depth(n - 1) }
}
pub fn main() -> String {
    "${depth(1000000)}"
}
