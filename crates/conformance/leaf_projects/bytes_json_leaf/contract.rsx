pub struct Error {
    pub message: String,
}

pub struct Digest {
    pub size: Int,
    pub first: Int,
    pub last: Int,
}

pub enum Shape {
    Empty,
    Run { byte: Int, times: Int },
    Mixed(Int),
}

pub enum Level {
    Low,
    High,
}

pub fn reverse(data: Bytes) -> Bytes

pub fn digest(data: Bytes) -> Digest

pub fn shape(data: Bytes) -> Shape

pub fn level(n: Int) -> Level

pub fn find(key: String) -> Result<Bytes, Error>

pub fn describe(shape: Shape) -> String

pub fn grow(digest: Digest) -> Digest
