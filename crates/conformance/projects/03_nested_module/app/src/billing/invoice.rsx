use billing/tax

pub fn gross(net: Int) -> Int {
    net + net * tax::rate() / 100
}
