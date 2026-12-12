pub struct Invoice {
    pub id: Int,
    pub amount: Int,
}

impl Invoice {
    pub fn label(self) -> String {
        "#${self.id}"
    }

    pub fn raise(mut self, by: Int) {
        self.amount += by
    }
}

pub fn first() -> Invoice {
    Invoice { id: 1, amount: 10 }
}
