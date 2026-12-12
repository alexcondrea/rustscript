pub enum Status {
    Open,
    Paid,
    Refused { reason: String },
}

pub struct Invoice {
    pub id: Int,
    pub amount: Decimal,
    pub status: Status,
}
