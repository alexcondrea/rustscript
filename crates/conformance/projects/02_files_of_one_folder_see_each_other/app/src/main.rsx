// expect: Invoice { id: 7, amount: 12 } 13
use billing::{Invoice}

pub fn main() {
    let invoice = billing::first()
    println("${invoice} ${billing::with_fee(invoice)}")
}
