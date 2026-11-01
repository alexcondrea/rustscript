// framework/leafs/src/leafs/sql.gleam
// Platform Leaf: Parameterized SQLite queries, atomic batch transactions, and typed row decoders.

import gleam/option.{type Option}

pub type Db

pub type Row

pub type SqlVal {
  Text(String)
  Int(Int)
  Float(Float)
  Bool(Bool)
  Null
}

pub type Statement {
  Statement(sql: String, params: List(SqlVal))
}

pub fn statement(sql: String, params: List(SqlVal)) -> Statement {
  Statement(sql: sql, params: params)
}

@external(javascript, "./sql_ffi.mjs", "open")
pub fn open(path: String) -> Db

@external(javascript, "./sql_ffi.mjs", "exec")
pub fn exec(db: Db, sql: String) -> Result(Nil, String)

@external(javascript, "./sql_ffi.mjs", "run")
pub fn run(db: Db, sql: String, params: List(SqlVal)) -> Result(Int, String)

@external(javascript, "./sql_ffi.mjs", "batch")
pub fn batch(db: Db, statements: List(Statement)) -> Result(Int, String)

@external(javascript, "./sql_ffi.mjs", "query")
pub fn query(db: Db, sql: String, params: List(SqlVal)) -> Result(List(Row), String)

@external(javascript, "./sql_ffi.mjs", "get_string")
pub fn get_string(row: Row, col: String) -> Result(String, Nil)

@external(javascript, "./sql_ffi.mjs", "get_int")
pub fn get_int(row: Row, col: String) -> Result(Int, Nil)

@external(javascript, "./sql_ffi.mjs", "get_float")
pub fn get_float(row: Row, col: String) -> Result(Float, Nil)

@external(javascript, "./sql_ffi.mjs", "get_bool")
pub fn get_bool(row: Row, col: String) -> Result(Bool, Nil)

@external(javascript, "./sql_ffi.mjs", "get_optional_string")
pub fn get_optional_string(row: Row, col: String) -> Option(String)

@external(javascript, "./sql_ffi.mjs", "get_optional_int")
pub fn get_optional_int(row: Row, col: String) -> Option(Int)

@external(javascript, "./sql_ffi.mjs", "to_json_string")
pub fn to_json_string(row: Row) -> String
