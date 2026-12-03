// expect error: call depth exceeded 1000 nested calls in `depth`; turn the recursion into a `for` loop or `.fold(...)`
use deep

pub fn main() {
    println("${deep::depth(0)}")
}
