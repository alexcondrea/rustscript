// framework/leafs/src/leafs/json.gleam
// Platform Leaf: Type-safe JSON generation, parsing, property decoding, and value decoders.

import gleam/option.{type Option}

pub type Json

pub type Value

@external(javascript, "./json_ffi.mjs", "string")
pub fn string(val: String) -> Json

@external(javascript, "./json_ffi.mjs", "int")
pub fn int(val: Int) -> Json

@external(javascript, "./json_ffi.mjs", "float")
pub fn float(val: Float) -> Json

@external(javascript, "./json_ffi.mjs", "bool")
pub fn bool(val: Bool) -> Json

@external(javascript, "./json_ffi.mjs", "null_val")
pub fn null() -> Json

@external(javascript, "./json_ffi.mjs", "object")
pub fn object(fields: List(#(String, Json))) -> Json

@external(javascript, "./json_ffi.mjs", "array")
pub fn array(items: List(Json)) -> Json

@external(javascript, "./json_ffi.mjs", "to_string")
pub fn to_string(json: Json) -> String

@external(javascript, "./json_ffi.mjs", "parse")
pub fn parse(raw: String) -> Result(Value, String)

// Object property decoders
@external(javascript, "./json_ffi.mjs", "get_string")
pub fn get_string(val: Value, key: String) -> Result(String, Nil)

@external(javascript, "./json_ffi.mjs", "get_int")
pub fn get_int(val: Value, key: String) -> Result(Int, Nil)

@external(javascript, "./json_ffi.mjs", "get_float")
pub fn get_float(val: Value, key: String) -> Result(Float, Nil)

@external(javascript, "./json_ffi.mjs", "get_bool")
pub fn get_bool(val: Value, key: String) -> Result(Bool, Nil)

@external(javascript, "./json_ffi.mjs", "get_object")
pub fn get_object(val: Value, key: String) -> Result(Value, Nil)

@external(javascript, "./json_ffi.mjs", "get_list")
pub fn get_list(val: Value, key: String) -> Result(List(Value), Nil)

@external(javascript, "./json_ffi.mjs", "get_optional_string")
pub fn get_optional_string(val: Value, key: String) -> Option(String)

@external(javascript, "./json_ffi.mjs", "get_optional_int")
pub fn get_optional_int(val: Value, key: String) -> Option(Int)

// Direct Value decoders (for top-level arrays or list elements)
@external(javascript, "./json_ffi.mjs", "as_string")
pub fn as_string(val: Value) -> Result(String, Nil)

@external(javascript, "./json_ffi.mjs", "as_int")
pub fn as_int(val: Value) -> Result(Int, Nil)

@external(javascript, "./json_ffi.mjs", "as_float")
pub fn as_float(val: Value) -> Result(Float, Nil)

@external(javascript, "./json_ffi.mjs", "as_bool")
pub fn as_bool(val: Value) -> Result(Bool, Nil)

@external(javascript, "./json_ffi.mjs", "as_list")
pub fn as_list(val: Value) -> Result(List(Value), Nil)
