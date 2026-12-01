// expect: Invoice { id: 7, amount: 12 } 13
use billing::{Invoice}

pub fn main() -> String {
    let invoice = billing::first()
    "${invoice} ${billing::with_fee(invoice)}"
}
