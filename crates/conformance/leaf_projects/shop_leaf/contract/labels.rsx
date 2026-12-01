pub struct Label {
    pub sku: String,
    pub text: String,
}

pub fn label(sku: String) -> Label

pub capability Printer {
    fn print(label: Label) -> Int !Printer
}
