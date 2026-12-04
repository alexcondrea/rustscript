//! Native SQLite Capability Leaf (`std/sql`) powered by `rusqlite`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use rsc_diagnostics::display_name;
use rsc_ir::{Decimal, Ty};
use rsc_vm::{CapabilityCallCtx, CompiledProgram, HostCapabilityHandler, StructVal, Value};
use rusqlite::types::{Value as SqlVal, ValueRef};
use rusqlite::{Connection, Row};

use crate::json::{eval_simple_ir_default, parse_iso_unix};

/// Shared SQLite database handle backing `Sql.query`, `Sql.query_optional`, and `Sql.execute`.
#[derive(Clone)]
pub struct SqlState {
    conn: Arc<Mutex<Connection>>,
}

impl SqlState {
    /// Opens a fresh deterministic `:memory:` SQLite database.
    pub fn in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("failed to open in-memory SQLite: {e}"))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Opens (or creates) a file-backed SQLite database.
    pub fn open_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let conn = Connection::open(path.as_ref()).map_err(|e| {
            format!(
                "failed to open SQLite database `{}`: {e}",
                path.as_ref().display()
            )
        })?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Runs a batch of SQL DDL/seed statements (convenient for test setup & migrations).
    pub fn execute_batch(&self, sql: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "SQLite connection lock poisoned".to_string())?;
        conn.execute_batch(sql)
            .map_err(|e| format!("SQLite batch error: {e}"))
    }
}

/// Builds the host capability handler for `Sql`.
pub fn make_sql_handler(state: SqlState) -> HostCapabilityHandler {
    Arc::new(move |ctx, args| handle_sql(&state, ctx, args))
}

fn handle_sql(
    state: &SqlState,
    ctx: &CapabilityCallCtx<'_>,
    args: &[Value],
) -> Result<Value, String> {
    let Some(Value::String(sql)) = args.first() else {
        return Err(format!(
            "`Sql.{}` expects `sql: String` as first argument",
            ctx.method
        ));
    };
    let raw_params = match args.get(1) {
        Some(Value::List(ps)) => ps.as_slice(),
        None => &[],
        Some(other) => {
            return Err(format!(
                "`Sql.{}` expects `params: List<SqlParam>`, got {other}",
                ctx.method
            ));
        }
    };

    let sql_params = match bind_params(raw_params) {
        Ok(ps) => ps,
        Err(e) => return Ok(make_sql_err(ctx.program, e)),
    };

    let conn = state
        .conn
        .lock()
        .map_err(|_| "SQLite connection lock poisoned".to_string())?;

    match ctx.method {
        "execute" => {
            let mut stmt = match conn.prepare(sql) {
                Ok(s) => s,
                Err(e) => return Ok(make_sql_err(ctx.program, e.to_string())),
            };
            match stmt.execute(rusqlite::params_from_iter(sql_params.iter())) {
                Ok(changed) => Ok(make_ok(Value::Int(changed as i64))),
                Err(e) => Ok(make_sql_err(ctx.program, e.to_string())),
            }
        }
        "query" => {
            let Some(row_ty) = ctx.type_arg else {
                return Err("`Sql.query<T>` requires a concrete type argument `T`".into());
            };
            let mut stmt = match conn.prepare(sql) {
                Ok(s) => s,
                Err(e) => return Ok(make_sql_err(ctx.program, e.to_string())),
            };
            let col_names: Vec<String> = stmt
                .column_names()
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            let mut rows = match stmt.query(rusqlite::params_from_iter(sql_params.iter())) {
                Ok(r) => r,
                Err(e) => return Ok(make_sql_err(ctx.program, e.to_string())),
            };
            let mut out = Vec::new();
            loop {
                match rows.next() {
                    Ok(Some(row)) => match decode_row(row, &col_names, row_ty, ctx.program) {
                        Ok(v) => out.push(v),
                        Err(e) => return Ok(make_sql_err(ctx.program, e)),
                    },
                    Ok(None) => break,
                    Err(e) => return Ok(make_sql_err(ctx.program, e.to_string())),
                }
            }
            Ok(make_ok(Value::List(Arc::new(out))))
        }
        "query_optional" => {
            let Some(row_ty) = ctx.type_arg else {
                return Err("`Sql.query_optional<T>` requires a concrete type argument `T`".into());
            };
            let mut stmt = match conn.prepare(sql) {
                Ok(s) => s,
                Err(e) => return Ok(make_sql_err(ctx.program, e.to_string())),
            };
            let col_names: Vec<String> = stmt
                .column_names()
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            let mut rows = match stmt.query(rusqlite::params_from_iter(sql_params.iter())) {
                Ok(r) => r,
                Err(e) => return Ok(make_sql_err(ctx.program, e.to_string())),
            };
            match rows.next() {
                Ok(Some(row)) => match decode_row(row, &col_names, row_ty, ctx.program) {
                    Ok(v) => Ok(make_ok(Value::Option(Some(Box::new(v))))),
                    Err(e) => Ok(make_sql_err(ctx.program, e)),
                },
                Ok(None) => Ok(make_ok(Value::Option(None))),
                Err(e) => Ok(make_sql_err(ctx.program, e.to_string())),
            }
        }
        other => Err(format!("unknown method `Sql.{other}`")),
    }
}

fn make_ok(val: Value) -> Value {
    Value::Result {
        is_ok: true,
        val: Box::new(val),
    }
}

fn make_sql_err(program: &CompiledProgram, msg: String) -> Value {
    let err_val = if program.structs.contains_key("Error") {
        Value::Struct(Arc::new(StructVal {
            name: "Error".to_string(),
            fields: vec![("message".to_string(), Value::String(Arc::new(msg)))],
        }))
    } else {
        Value::String(Arc::new(msg))
    };
    Value::Result {
        is_ok: false,
        val: Box::new(err_val),
    }
}

fn bind_params(params: &[Value]) -> Result<Vec<SqlVal>, String> {
    let mut out = Vec::with_capacity(params.len());
    for p in params {
        out.push(value_to_sql(p)?);
    }
    Ok(out)
}

fn value_to_sql(v: &Value) -> Result<SqlVal, String> {
    match v {
        Value::Int(n) => Ok(SqlVal::Integer(*n)),
        Value::Float(f) => Ok(SqlVal::Real(*f)),
        Value::Decimal(d) => Ok(SqlVal::Text(d.to_string())),
        Value::Bool(b) => Ok(SqlVal::Integer(if *b { 1 } else { 0 })),
        Value::String(s) => Ok(SqlVal::Text((**s).clone())),
        Value::Bytes(b) => Ok(SqlVal::Blob((**b).clone())),
        Value::DateTime(ts) => Ok(SqlVal::Text(format_unix_iso(*ts))),
        Value::Option(None) | Value::Unit => Ok(SqlVal::Null),
        Value::Option(Some(inner)) => value_to_sql(inner),
        other => Err(format!("unsupported SQL parameter value `{other}`")),
    }
}

fn decode_row(
    row: &Row<'_>,
    col_names: &[String],
    ty: &Ty,
    program: &CompiledProgram,
) -> Result<Value, String> {
    match ty {
        Ty::Struct { name, .. } => {
            let shown = display_name(name);
            let Some(struct_def) = program.structs.get(name) else {
                return Err(format!("unknown struct `{shown}` in Sql query"));
            };
            let mut fields = Vec::with_capacity(struct_def.fields.len());
            for f in &struct_def.fields {
                let col_idx = col_names.iter().position(|c| c == &f.name).or_else(|| {
                    col_names
                        .iter()
                        .position(|c| c.eq_ignore_ascii_case(&f.name))
                });

                let fv = if let Some(idx) = col_idx {
                    let cell = row
                        .get_ref(idx)
                        .map_err(|e| format!("failed reading column `{}`: {e}", f.name))?;
                    if matches!(cell, ValueRef::Null) {
                        if matches!(f.ty, Ty::Option(_)) {
                            Value::Option(None)
                        } else if let Some(def_expr) = &f.default {
                            eval_simple_ir_default(def_expr).ok_or_else(|| {
                                format!("NULL value for non-optional field `{}.{}`", shown, f.name)
                            })?
                        } else {
                            return Err(format!(
                                "NULL value for non-optional field `{}.{}`",
                                name, f.name
                            ));
                        }
                    } else {
                        cell_to_rsc(cell, &f.ty)?
                    }
                } else if matches!(f.ty, Ty::Option(_)) {
                    Value::Option(None)
                } else if let Some(def_expr) = &f.default {
                    eval_simple_ir_default(def_expr).ok_or_else(|| {
                        format!("SQL result missing column `{}` for `{shown}`", f.name)
                    })?
                } else {
                    return Err(format!(
                        "SQL result missing column `{}` for `{shown}`",
                        f.name
                    ));
                };

                fields.push((f.name.clone(), fv));
            }
            Ok(Value::Struct(Arc::new(StructVal {
                name: name.clone(),
                fields,
            })))
        }
        other => {
            let cell = row
                .get_ref(0)
                .map_err(|e| format!("failed reading column 0: {e}"))?;
            cell_to_rsc(cell, other)
        }
    }
}

fn cell_to_rsc(cell: ValueRef<'_>, ty: &Ty) -> Result<Value, String> {
    if let Ty::Option(inner) = ty {
        return match cell {
            ValueRef::Null => Ok(Value::Option(None)),
            other => Ok(Value::Option(Some(Box::new(cell_to_rsc(other, inner)?)))),
        };
    }

    match ty {
        Ty::Int => match cell {
            ValueRef::Integer(i) => Ok(Value::Int(i)),
            ValueRef::Real(f) => Ok(Value::Int(f as i64)),
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                s.trim()
                    .parse::<i64>()
                    .map(Value::Int)
                    .map_err(|_| format!("cannot parse `{s}` as Int"))
            }
            other => Err(format!("expected Int SQL cell, got {other:?}")),
        },
        Ty::Float => match cell {
            ValueRef::Real(f) => Ok(Value::Float(f)),
            ValueRef::Integer(i) => Ok(Value::Float(i as f64)),
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                s.trim()
                    .parse::<f64>()
                    .map(Value::Float)
                    .map_err(|_| format!("cannot parse `{s}` as Float"))
            }
            other => Err(format!("expected Float SQL cell, got {other:?}")),
        },
        Ty::Decimal => match cell {
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                Decimal::parse(s)
                    .map(Value::Decimal)
                    .ok_or_else(|| format!("cannot parse `{s}` as Decimal"))
            }
            ValueRef::Integer(i) => Ok(Value::Decimal(Decimal::from_int(i))),
            ValueRef::Real(f) => Decimal::parse(&f.to_string())
                .map(Value::Decimal)
                .ok_or_else(|| format!("cannot parse `{f}` as Decimal")),
            other => Err(format!("expected Decimal SQL cell, got {other:?}")),
        },
        Ty::Bool => match cell {
            ValueRef::Integer(i) => Ok(Value::Bool(i != 0)),
            ValueRef::Real(f) => Ok(Value::Bool(f != 0.0)),
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                Ok(Value::Bool(matches!(s.trim(), "1" | "true" | "TRUE")))
            }
            other => Err(format!("expected Bool SQL cell, got {other:?}")),
        },
        Ty::String => match cell {
            ValueRef::Text(b) => Ok(Value::String(Arc::new(
                String::from_utf8_lossy(b).into_owned(),
            ))),
            ValueRef::Integer(i) => Ok(Value::String(Arc::new(i.to_string()))),
            ValueRef::Real(f) => Ok(Value::String(Arc::new(f.to_string()))),
            ValueRef::Blob(b) => Ok(Value::String(Arc::new(
                String::from_utf8_lossy(b).into_owned(),
            ))),
            ValueRef::Null => Err("unexpected NULL for non-optional String".into()),
        },
        Ty::Bytes => match cell {
            ValueRef::Blob(b) | ValueRef::Text(b) => Ok(Value::Bytes(Arc::new(b.to_vec()))),
            other => Err(format!("expected Bytes SQL cell, got {other:?}")),
        },
        Ty::DateTime => match cell {
            ValueRef::Integer(i) => Ok(Value::DateTime(i)),
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                parse_iso_unix(s)
                    .map(Value::DateTime)
                    .ok_or_else(|| format!("cannot parse `{s}` as DateTime"))
            }
            other => Err(format!("expected DateTime SQL cell, got {other:?}")),
        },
        other => Err(format!("cannot decode SQL cell into `{}`", other.display())),
    }
}

fn format_unix_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}
