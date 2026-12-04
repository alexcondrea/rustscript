pub struct Error {
    pub message: String,
}

pub fn gross(net: Int) -> Int

pub capability Stock {
    fn take(sku: String, count: Int) -> Result<Int, Error>
        requires count > 0 else "a sale takes at least one piece"
    fn left(sku: String) -> Int
}
