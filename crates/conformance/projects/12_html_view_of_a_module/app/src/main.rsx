// expect: <ul><li>a &amp; b</li><li>c</li></ul>
use views

pub fn main() -> String {
    views::list(["a & b", "c"]).render()
}
