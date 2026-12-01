pub struct Invoice {
    pub id: Int,
    secret: Int,
}

impl Invoice {
    fn hidden(self) -> Int {
        self.secret + 1
    }
}

pub fn first() -> Invoice {
    Invoice { id: 1, secret: 42 }
}
