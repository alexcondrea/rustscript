pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
}

// The JSON codec, built into the compiler. `Json` is the type of a JSON
// value whose shape is not known in advance; a file names it after
// `use std/json::{Json}`.
// `indent` puts every element of an object or a list on a line of its
// own, indented once more for each level: `"  "` or `"\t"`.
pub fn encode<T>(val: T, indent: String = "") -> String
pub fn decode<T>(raw: String) -> Result<T, Error>
pub fn parse(raw: String) -> Result<Json, Error>

// A field of a JSON Merge Patch body (RFC 7386). `decode` reads a missing
// field as `Absent`, `null` as `Null` and any other value as `Set`;
// `encode` leaves an `Absent` field out of its object and writes `null`
// for an `Absent` anywhere else.
pub enum Patch<T> {
    Absent,
    Null,
    Set(T),
}
