// expect error: function `fee` is private to module `billing`
use billing

pub fn main() {
    println("${billing::fee()}")
}
