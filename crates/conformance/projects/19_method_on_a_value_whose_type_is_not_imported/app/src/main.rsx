// expect: #1 10 15
use billing

pub fn main() {
    var invoice = billing::first()
    let before = invoice.amount
    invoice.raise(5)
    println("${invoice.label()} ${before} ${invoice.amount}")
}
