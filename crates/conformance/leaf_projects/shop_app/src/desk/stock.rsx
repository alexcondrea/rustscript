use shop_leaf::{Stock}

pub fn remaining(sku: String) -> Int !Stock {
    Stock.left(sku)
}
