// expect error: field `secret` of `Invoice` is private to its module
use billing::{Invoice}

pub fn main() {
    let invoice = billing::first()
    let built = Invoice { id: 2, secret: 7 }
    println("${invoice.secret} ${invoice.hidden()} ${built.secret}")
}
