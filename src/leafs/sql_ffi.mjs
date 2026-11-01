import { Database } from "bun:sqlite";
import { Ok, Error, toList } from "../gleam.mjs";
import { Some, None } from "../../gleam_stdlib/gleam/option.mjs";
import { Null } from "./sql.mjs";

export function open(path) {
  return new Database(path);
}

export function exec(db, sql) {
  try {
    db.run(sql);
    return new Ok(1);
  } catch (err) {
    return new Error(String(err.message || err));
  }
}

function unpackParams(params) {
  const result = [];
  for (const p of params) {
    if (p instanceof Null) {
      result.push(null);
    } else {
      result.push(p[0]);
    }
  }
  return result;
}

export function run(db, sql, params) {
  try {
    const rawParams = unpackParams(params);
    const query = db.query(sql);
    const info = query.run(...rawParams);
    return new Ok(info.changes || 0);
  } catch (err) {
    return new Error(String(err.message || err));
  }
}

export function query(db, sql, params) {
  try {
    const rawParams = unpackParams(params);
    const statement = db.query(sql);
    const rows = statement.all(...rawParams);
    return new Ok(toList(rows));
  } catch (err) {
    return new Error(String(err.message || err));
  }
}

export function get_string(row, col) {
  if (row && col in row && row[col] !== null && row[col] !== undefined) {
    return new Ok(String(row[col]));
  }
  return new Error(undefined);
}

export function get_int(row, col) {
  if (row && col in row && typeof row[col] === "number") {
    return new Ok(Math.round(row[col]));
  }
  return new Error(undefined);
}

export function get_float(row, col) {
  if (row && col in row && typeof row[col] === "number") {
    return new Ok(row[col]);
  }
  return new Error(undefined);
}

export function get_bool(row, col) {
  if (row && col in row) {
    const val = row[col];
    if (typeof val === "boolean") return new Ok(val);
    if (typeof val === "number") return new Ok(val === 1);
  }
  return new Error(undefined);
}

export function get_optional_string(row, col) {
  if (row && col in row && row[col] !== null && row[col] !== undefined) {
    return new Some(String(row[col]));
  }
  return new None();
}

export function get_optional_int(row, col) {
  if (row && col in row && row[col] !== null && row[col] !== undefined) {
    return new Some(Math.round(Number(row[col])));
  }
  return new None();
}

export function to_json_string(row) {
  return JSON.stringify(row);
}
