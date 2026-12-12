pub enum Status {
    Open,
    Paid,
}

pub struct Invoice {
    pub id: Int,
    pub status: Status,
}
