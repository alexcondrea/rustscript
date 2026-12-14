use bytes_leaf::{Digest, Shape, Level, Error}
use std/errors::{ErrorKind}
use std/list
use std/text

fn megabyte() -> Bytes {
    Bytes.from_utf8("ab".repeat(524288))
}

pub fn megabyte_there_and_back() -> String {
    let data = megabyte()
    let back = bytes_leaf::reverse(bytes_leaf::reverse(data))
    "${back.len()} ${back == data} ${bytes_leaf::reverse(data).slice(0, 2).to_utf8()}"
}

pub fn digest_of_a_megabyte() -> String {
    let digest: Digest = bytes_leaf::digest(megabyte())
    "${digest.size} ${digest.first} ${digest.last}"
}

pub fn shapes() -> String {
    let shown = for data in [Bytes.from_utf8(""), Bytes.from_utf8("aaa"), Bytes.from_utf8("ab")] {
        match bytes_leaf::shape(data) {
            Shape::Empty => "empty",
            Shape::Run { byte, times } => "run ${byte}x${times}",
            Shape::Mixed(size) => "mixed ${size}",
        }
    }
    shown.join(", ")
}

fn level_name(level: Level) -> String {
    match level {
        Level::Low => "low",
        Level::High => "high",
    }
}

pub fn levels() -> String {
    "${level_name(bytes_leaf::level(3))} ${level_name(bytes_leaf::level(30))}"
}

fn kind_of(outcome: Result<Bytes, Error>) -> String {
    match outcome {
        Ok(found) => "found ${found.len()}",
        Err(error) => match error.kind {
            ErrorKind::Invalid => "Invalid",
            ErrorKind::NotFound => "NotFound ${error.message}",
            ErrorKind::Conflict => "Conflict",
            ErrorKind::Internal => "Internal",
        },
    }
}

pub fn lookups() -> String {
    "${kind_of(bytes_leaf::find("one"))}; ${kind_of(bytes_leaf::find("two"))}"
}

pub fn arguments() -> String {
    let grown = bytes_leaf::grow(Digest { size: 1, first: 2, last: 3 })
    "${bytes_leaf::describe(Shape::Run { byte: 97, times: 3 })}; ${bytes_leaf::describe(Shape::Mixed(2))}; ${grown.size} ${grown.first} ${grown.last}"
}
