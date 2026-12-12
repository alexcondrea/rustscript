use archive::{Compression, Entry, Error}
use std/errors::{ErrorKind}

fn text() -> Bytes {
    Bytes.from_utf8("hello hello hello hello")
}

fn entries() -> List<Entry> {
    [Entry { name: "a.txt", data: text() }, Entry { name: "docs/b.bin", data: Bytes.from_int(7, 1) }]
}

pub fn main() -> Result<(), Error> {
    let zipped = archive::write_zip(entries())?
    let back = archive::read_zip(zipped)?
    println("${back.len()} ${back == entries()}")
    Ok(())
}

test "each compression unpacks to what it packed" {
    let gz = archive::compress(text())
    let zlib = archive::compress(text(), Compression::Zlib, 9)
    let raw = archive::compress(text(), Compression::Deflate, 0)
    assert_eq(archive::decompress(gz), Ok(text()))
    assert_eq(archive::decompress(zlib, Compression::Zlib), Ok(text()))
    assert_eq(archive::decompress(raw, Compression::Deflate), Ok(text()))
    assert_eq(gz.slice(0, 2).to_hex(), "1f8b")
    assert(raw.len() > text().len())
}

test "bytes of another format are invalid" {
    match archive::decompress(text()) {
        Ok(_) => assert(false),
        Err(e) => {
            assert_eq(e.kind, ErrorKind::Invalid)
            assert_eq(e.message, "the bytes are not gzip data")
        }
    }
}

test "unpacking more than the limit is invalid" {
    match archive::decompress(archive::compress(text()), Compression::Gzip, 10) {
        Ok(_) => assert(false),
        Err(e) => assert_eq(e.message, "the bytes unpack to more than 10 bytes"),
    }
}

test "a zip archive is read back with its entries in order" {
    let zipped = archive::write_zip(entries())
    match zipped {
        Ok(bytes) => {
            let back = archive::read_zip(bytes)
            assert_eq(back, Ok(entries()))
            assert_eq(archive::write_zip(entries()), Ok(bytes))
        }
        Err(_) => assert(false),
    }
}

test "a gzipped tar archive is read back" {
    match archive::write_tar(entries()) {
        Ok(tarred) => {
            let packed = archive::compress(tarred)
            match archive::decompress(packed) {
                Ok(unpacked) => assert_eq(archive::read_tar(unpacked), Ok(entries())),
                Err(_) => assert(false),
            }
        }
        Err(_) => assert(false),
    }
}

test "an entry that climbs out of its folder is refused" {
    match archive::write_zip([Entry { name: "../etc/passwd", data: text() }]) {
        Ok(_) => assert(false),
        Err(e) => assert_eq(e.kind, ErrorKind::Invalid),
    }
}

test "bytes that are no archive are invalid" {
    match archive::read_zip(text()) {
        Ok(_) => assert(false),
        Err(e) => assert_eq(e.kind, ErrorKind::Invalid),
    }
}

test "a cut off tar archive is invalid" {
    match archive::write_tar(entries()) {
        Ok(tarred) => match archive::read_tar(tarred.slice(0, 600)) {
            Ok(_) => assert(false),
            Err(e) => assert_eq(e.kind, ErrorKind::Invalid),
        },
        Err(_) => assert(false),
    }
}
