pub struct Error {
    pub message: String,
}

// The JSON codec, built into the compiler. `Json` is the type of a JSON
// value whose shape is not known in advance; a file names it after
// `use std/json::{Json}`.
pub fn encode<T>(val: T) -> String
pub fn decode<T>(raw: String) -> Result<T, Error>
pub fn parse(raw: String) -> Result<Json, Error>
