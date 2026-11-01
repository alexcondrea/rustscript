// src/leafs/json.gleam
// Platform Leaf: Type-safe JSON generation, parsing, and property decoding.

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
