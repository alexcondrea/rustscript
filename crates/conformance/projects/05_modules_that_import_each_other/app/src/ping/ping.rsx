use pong

pub fn ping(n: Int) -> String {
    if n == 0 {
        "0 ${last()}"
    } else {
        "${n} ${pong::pong(n - 1)}"
    }
}

pub fn last() -> String {
    "done"
}
