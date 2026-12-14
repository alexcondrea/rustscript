// expect: <ul><li>a &amp; b</li><li>c</li></ul>
use views

pub fn main() {
    println(views::list(["a & b", "c"]).render())
}
