use archive::{Compression}

pub fn main() {
    println("${archive::compress(Bytes.from_utf8("a"), Compression::Gzip, 10).len()}")
}
