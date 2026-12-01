pub enum Status {
    Open,
    Paid,
}

pub interface Named {
    fn name(self) -> String
}

pub struct Invoice {
    pub id: Int,
    pub status: Status,
}

impl Invoice {
    pub fn open(id: Int) -> Invoice {
        Invoice { id: id, status: Status::Open }
    }

    pub fn pay(mut self) {
        self.status = Status::Paid
    }

    pub fn describe(self) -> String {
        let status = match self.status {
            Status::Open => "open",
            Status::Paid => "paid",
        }
        "${self.name()} ${status}"
    }
}

impl Named for Invoice {
    pub fn name(self) -> String {
        "#${self.id}"
    }
}
