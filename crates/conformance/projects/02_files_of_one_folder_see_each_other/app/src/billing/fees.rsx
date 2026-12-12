pub fn with_fee(invoice: Invoice) -> Int {
    invoice.amount + fee()
}

fn fee() -> Int {
    1
}
