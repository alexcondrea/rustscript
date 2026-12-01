pub struct Invoice {
    pub id: Int,
    pub amount: Int,
}

pub fn first() -> Invoice {
    Invoice { id: 7, amount: 12 }
}
