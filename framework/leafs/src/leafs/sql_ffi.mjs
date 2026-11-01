import { Database } from "bun:sqlite";
import { Ok, Error, toList } from "../gleam.mjs";
import { Some, None } from "../../gleam_stdlib/gleam/option.mjs";
import { Null } from "./sql.mjs";

export function open(path) {
  return new Database(path);
}

export function exec(db, sql) {
  try {
    db.exec(sql);
    return new Ok(undefined);
  } catch (err) {
    return new Error(String(err.message || err));
  }
}

function unpackParams(params) {
  const result = [];
  for (const p of params) {
    if (p instanceof Null) {
      result.push(null);
    } else if (typeof p[0] === "boolean") {
      result.push(p[0] ? 1 : 0);
    } else {
      result.push(p[0]);
    }
  }
  return result;
}

export function run(db, sql, params) {
  try {
    const rawParams = unpackParams(params);
    const stmt = db.query(sql);
    const info = stmt.run(...rawParams);
    return new Ok(typeof info.changes === "number" ? info.changes : 0);
  } catch (err) {
    return new Error(String(err.message || err));
  }
}

export function batch(db, statements) {
  try {
    let totalChanges = 0;
    const tx = db.transaction((stmts) => {
      for (const s of stmts) {
        const rawParams = unpackParams(s.params);
        const info = db.query(s.sql).run(...rawParams);
        totalChanges += typeof info.changes === "number" ? info.changes : 0;
      }
    });
    tx(statements);
    return new Ok(totalChanges);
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
  if (row && col in row && typeof row[col] === "number") {
    return new Some(Math.round(row[col]));
  }
  return new None();
}

export function to_json_string(row) {
  return JSON.stringify(row);
}
