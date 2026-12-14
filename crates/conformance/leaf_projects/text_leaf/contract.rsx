pub struct Error {
    pub message: String,
}

pub struct Stats {
    pub words: Int,
    pub letters: Int,
}

pub fn shout(text: String) -> String

pub fn stats(text: String) -> Stats

pub fn number(text: String) -> Result<Int, Error>

pub fn lookup(key: String) -> Result<Int, Error>

pub fn repeat(text: String, times: Int = 2) -> String
    requires times > 0 else "at least once"

pub fn missing(text: String) -> String

pub fn broken(text: String) -> String
