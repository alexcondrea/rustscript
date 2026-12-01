// expect: 42 43 7
use billing::{Invoice}

pub fn main() -> String {
    let invoice = billing::first()
    let built = Invoice { id: 2, secret: 7 }
    "${invoice.secret} ${invoice.hidden()} ${built.secret}"
}
