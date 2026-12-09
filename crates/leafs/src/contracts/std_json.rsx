pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
}

// The JSON codec, built into the compiler. `Json` is the type of a JSON
// value whose shape is not known in advance; a file names it after
// `use std/json::{Json}`.
pub fn encode<T>(val: T) -> String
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
