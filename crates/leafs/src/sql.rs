//! Native SQLite Capability Leaf (`std/sql`) powered by `rusqlite`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use rsc_diagnostics::display_name;
use rsc_ir::{Decimal, IrEnumDef, Ty};
use rsc_vm::{
    BigInt, CapabilityCallCtx, CompiledProgram, FieldDefaults, HostCapabilityHandler, StructVal,
    TransactionId, Value, parse_big_int,
};
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::types::{Value as SqlVal, ValueRef};
use rusqlite::{Connection, Row};

use crate::json::{instant_of_unix, parse_iso_instant};

/// Shared SQLite database handle backing `Sql.query`, `Sql.query_optional`, and `Sql.execute`.
#[derive(Clone)]
pub struct SqlState {
    conn: Arc<OnceLock<Mutex<Connection>>>,
    /// The file a database opened with [`SqlState::open_file`] lives in,
    /// opened at the first `Sql` call so a program that never uses `Sql`
    /// leaves no file behind.
    file: Option<Arc<PathBuf>>,
    /// The `Sql.transaction` that is open, if one is. A call from outside it
    /// waits until it ends, so nothing else is written into it.
    open: Arc<(Mutex<Option<TransactionId>>, Condvar)>,
}

const POISONED: &str = "SQLite connection lock poisoned";

impl SqlState {
    /// Opens a fresh deterministic `:memory:` SQLite database.
    pub fn in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("failed to open in-memory SQLite: {e}"))?;
        Ok(Self::over(conn))
    }

    /// A file-backed SQLite database, opened (or created) at the first
    /// `Sql` call; a path that cannot be opened is an error of that call.
    pub fn open_file(path: impl AsRef<Path>) -> Result<Self, String> {
        Ok(Self {
            conn: Arc::default(),
            file: Some(Arc::new(path.as_ref().to_path_buf())),
            open: Arc::default(),
        })
    }

    fn over(conn: Connection) -> Self {
        Self {
            conn: Arc::new(OnceLock::from(Mutex::new(conn))),
            file: None,
            open: Arc::default(),
        }
    }

    /// Runs `work` on the connection: at once inside the open transaction
    /// `transaction`, otherwise once no transaction is open.
    fn with_conn<R>(
        &self,
        transaction: Option<TransactionId>,
        work: impl FnOnce(&Connection) -> R,
    ) -> Result<R, String> {
        let owner = self.lock_open()?;
        if transaction.is_some() && *owner == transaction {
            drop(owner);
            return Ok(work(&*self.lock_conn()?));
        }
        let _closed = self.wait_until_closed(owner)?;
        Ok(work(&*self.lock_conn()?))
    }

    fn lock_open(&self) -> Result<MutexGuard<'_, Option<TransactionId>>, String> {
        self.open.0.lock().map_err(|_| POISONED.to_string())
    }

    fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>, String> {
        if self.conn.get().is_none()
            && let Some(path) = &self.file
        {
            let conn = Connection::open(path.as_path())
                .map_err(|e| format!("failed to open SQLite database `{}`: {e}", path.display()))?;
            let _ = self.conn.set(Mutex::new(conn));
        }
        self.conn
            .get()
            .ok_or_else(|| "no SQLite database is open".to_string())?
            .lock()
            .map_err(|_| POISONED.to_string())
    }

    fn wait_until_closed<'a>(
        &'a self,
        mut owner: MutexGuard<'a, Option<TransactionId>>,
    ) -> Result<MutexGuard<'a, Option<TransactionId>>, String> {
        while owner.is_some() {
            owner = self.open.1.wait(owner).map_err(|_| POISONED.to_string())?;
        }
        Ok(owner)
    }

    fn begin(&self, transaction: TransactionId) -> Result<Value, String> {
        let mut owner = self.wait_until_closed(self.lock_open()?)?;
        if let Err(e) = self.lock_conn()?.execute_batch("BEGIN") {
            return Ok(sql_error(&e));
        }
        *owner = Some(transaction);
        Ok(make_ok(Value::Unit))
    }

    /// Commits the open transaction, or rolls it back when `commit` is
    /// false or the commit fails, and lets the waiting calls in.
    fn end(&self, transaction: TransactionId, commit: bool) -> Result<Value, String> {
        let mut owner = self.lock_open()?;
        if *owner != Some(transaction) {
            return Err("`Sql.transaction` ended a transaction that is not open".to_string());
        }
        let conn = self.lock_conn()?;
        let committed = if commit {
            conn.execute_batch("COMMIT").map_err(|e| e.to_string())
        } else {
            Ok(())
        };
        if !conn.is_autocommit() {
            let _ = conn.execute_batch("ROLLBACK");
        }
        drop(conn);
        *owner = None;
        self.open.1.notify_all();
        Ok(match committed {
            Ok(()) => make_ok(Value::Unit),
            Err(message) => make_sql_err(message),
        })
    }

    /// Runs a batch of SQL DDL/seed statements (convenient for test setup & migrations).
    pub fn execute_batch(&self, sql: &str) -> Result<(), String> {
        self.with_conn(None, |conn| conn.execute_batch(sql))?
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
    match (ctx.method, ctx.transaction) {
        ("transaction.begin", Some(transaction)) => return state.begin(transaction),
        ("transaction.commit", Some(transaction)) => return state.end(transaction, true),
        ("transaction.rollback", Some(transaction)) => return state.end(transaction, false),
        _ => {}
    }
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

    let sql_params = match bind_params(raw_params, ctx.program) {
        Ok(ps) => ps,
        Err(e) => return Ok(make_sql_err(e)),
    };

    state.with_conn(ctx.transaction, |conn| {
        run_statement(conn, ctx, sql, &sql_params)
    })?
}

fn run_statement(
    conn: &Connection,
    ctx: &CapabilityCallCtx<'_>,
    sql: &str,
    sql_params: &[SqlVal],
) -> Result<Value, String> {
    match ctx.method {
        "execute" => {
            let mut batch = rusqlite::Batch::new(conn, sql);
            let mut stmt = match batch.next() {
                Ok(Some(s)) => s,
                Ok(None) => {
                    return Ok(make_sql_err("`Sql.execute` has no statement to run".into()));
                }
                Err(e) => return Ok(sql_error(&e)),
            };
            if !matches!(batch.next(), Ok(None)) {
                return Ok(make_sql_err(
                    "`Sql.execute` runs one statement; run several with `Sql.execute_batch(sql)`"
                        .into(),
                ));
            }
            match stmt.execute(rusqlite::params_from_iter(sql_params.iter())) {
                Ok(changed) => Ok(make_ok(Value::Int(changed as i64))),
                Err(e) => Ok(sql_error(&e)),
            }
        }
        "execute_batch" => match conn.execute_batch(sql) {
            Ok(()) => Ok(make_ok(Value::Unit)),
            Err(e) => Ok(sql_error(&e)),
        },
        "query" => {
            let Some(row_ty) = ctx.type_arg else {
                return Err("`Sql.query<T>` requires a concrete type argument `T`".into());
            };
            let mut stmt = match conn.prepare(sql) {
                Ok(s) => s,
                Err(e) => return Ok(sql_error(&e)),
            };
            let col_names: Vec<String> = stmt
                .column_names()
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            let mut rows = match stmt.query(rusqlite::params_from_iter(sql_params.iter())) {
                Ok(r) => r,
                Err(e) => return Ok(sql_error(&e)),
            };
            let mut out = Vec::new();
            loop {
                match rows.next() {
                    Ok(Some(row)) => {
                        match decode_row(row, &col_names, row_ty, ctx.program, ctx.field_defaults) {
                            Ok(v) => out.push(v),
                            Err(e) => return Ok(make_sql_err(e)),
                        }
                    }
                    Ok(None) => break,
                    Err(e) => return Ok(sql_error(&e)),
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
                Err(e) => return Ok(sql_error(&e)),
            };
            let col_names: Vec<String> = stmt
                .column_names()
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            let mut rows = match stmt.query(rusqlite::params_from_iter(sql_params.iter())) {
                Ok(r) => r,
                Err(e) => return Ok(sql_error(&e)),
            };
            match rows.next() {
                Ok(Some(row)) => {
                    match decode_row(row, &col_names, row_ty, ctx.program, ctx.field_defaults) {
                        Ok(v) => Ok(make_ok(Value::Option(Some(Box::new(v))))),
                        Err(e) => Ok(make_sql_err(e)),
                    }
                }
                Ok(None) => Ok(make_ok(Value::Option(None))),
                Err(e) => Ok(sql_error(&e)),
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

fn make_sql_err(msg: String) -> Value {
    crate::std_error_result(msg)
}

/// What SQLite answered, as an `Err`: a duplicate of a unique key is a
/// `Conflict`, everything else `Internal`.
const UNIQUE_CONFLICT_MESSAGE: &str = "a row with the same unique key already exists";

fn sql_error(error: &rusqlite::Error) -> Value {
    let is_unique_violation = matches!(
        error.sqlite_error(),
        Some(failure) if matches!(
            failure.extended_code,
            rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE | rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
        )
    );
    if is_unique_violation {
        // The SQLite text names the table and column; it goes to the log
        // only, so a handler that passes the error on does not send it.
        crate::log::emit(crate::log::Level::Warn, &format!("sql: {error}"), &[]);
        return crate::std_error_result_of_kind(
            UNIQUE_CONFLICT_MESSAGE.to_string(),
            rsc_vm::ERROR_KIND_CONFLICT,
        );
    }
    crate::std_error_result_of_kind(error.to_string(), rsc_vm::ERROR_KIND_INTERNAL)
}

fn bind_params(params: &[Value], program: &CompiledProgram) -> Result<Vec<SqlVal>, String> {
    let mut out = Vec::with_capacity(params.len());
    for p in params {
        out.push(value_to_sql(p, program)?);
    }
    Ok(out)
}

fn value_to_sql(v: &Value, program: &CompiledProgram) -> Result<SqlVal, String> {
    match v {
        Value::Int(n) => Ok(SqlVal::Integer(*n)),
        Value::Float(f) => Ok(SqlVal::Real(*f)),
        Value::Decimal(d) => Ok(SqlVal::Text(d.to_string())),
        Value::BigInt(n) => Ok(SqlVal::Text(n.to_string())),
        Value::Bool(b) => Ok(SqlVal::Integer(if *b { 1 } else { 0 })),
        Value::String(s) => Ok(SqlVal::Text((**s).clone())),
        Value::Bytes(b) => Ok(SqlVal::Blob((**b).clone())),
        Value::DateTime(ts) => Ok(SqlVal::Text(rsc_vm::time::format_iso_for_sql(*ts))),
        Value::Duration(d) => Ok(SqlVal::Integer(*d)),
        Value::Date(days) => Ok(SqlVal::Text(rsc_vm::time::format_date(*days))),
        Value::Zone(zone) => Ok(SqlVal::Text(zone.name.clone())),
        Value::Option(None) | Value::Unit => Ok(SqlVal::Null),
        Value::Option(Some(inner)) => value_to_sql(inner, program),
        Value::Enum(e) => match crate::unit_enum(&e.enum_name, program) {
            Some(_) => Ok(SqlVal::Text(e.variant.clone())),
            None => Err(data_enum_err(&e.enum_name, program)),
        },
        other => Err(format!("unsupported SQL parameter value `{other}`")),
    }
}

fn decode_row(
    row: &Row<'_>,
    col_names: &[String],
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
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
                        } else if let Some(default) = defaults.get(&(name.clone(), f.name.clone()))
                        {
                            default.clone()
                        } else {
                            return Err(format!(
                                "NULL value for non-optional field `{}.{}`",
                                name, f.name
                            ));
                        }
                    } else {
                        cell_to_rsc(cell, &f.ty, &col_names[idx], program)?
                    }
                } else if let Some(default) = defaults.get(&(name.clone(), f.name.clone())) {
                    default.clone()
                } else if matches!(f.ty, Ty::Option(_)) {
                    Value::Option(None)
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
            let column = col_names.first().map(String::as_str).unwrap_or("?");
            cell_to_rsc(cell, other, column, program)
        }
    }
}

/// A cell as an error names it: `2`, `2.5`, `"yes"`.
fn shown_cell(cell: ValueRef<'_>) -> String {
    match cell {
        ValueRef::Null => "NULL".to_string(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Text(b) => format!("{:?}", String::from_utf8_lossy(b)),
        ValueRef::Blob(b) => format!("a BLOB of {} bytes", b.len()),
    }
}

fn bool_err(column: &str, cell: ValueRef<'_>) -> String {
    format!(
        "column `{column}` holds {}, which is not a `Bool`; store 0 or 1, or the text \"true\" or \"false\"",
        shown_cell(cell)
    )
}

fn data_enum_err(name: &str, program: &CompiledProgram) -> String {
    let shown = display_name(name);
    match program
        .enums
        .get(name)
        .and_then(IrEnumDef::variant_with_data)
    {
        Some(variant) => format!(
            "`{shown}` cannot be stored in SQL: it has the variant `{variant}`, which carries data"
        ),
        None => format!("unknown enum `{shown}` in Sql query"),
    }
}

fn enum_from_cell(
    cell: ValueRef<'_>,
    name: &str,
    column: &str,
    program: &CompiledProgram,
) -> Result<Value, String> {
    let Some(def) = crate::unit_enum(name, program) else {
        return Err(data_enum_err(name, program));
    };
    let shown = match cell {
        ValueRef::Text(b) => String::from_utf8_lossy(b).into_owned(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Null => "NULL".to_string(),
        ValueRef::Blob(b) => format!("a BLOB of {} bytes", b.len()),
    };
    let text = matches!(cell, ValueRef::Text(_)).then_some(shown.as_str());
    crate::unit_enum_from_text(def, text, &shown, Some(&format!("column `{column}`")))
}

fn cell_to_rsc(
    cell: ValueRef<'_>,
    ty: &Ty,
    column: &str,
    program: &CompiledProgram,
) -> Result<Value, String> {
    if let Ty::Option(inner) = ty {
        return match cell {
            ValueRef::Null => Ok(Value::Option(None)),
            other => Ok(Value::Option(Some(Box::new(cell_to_rsc(
                other, inner, column, program,
            )?)))),
        };
    }

    match ty {
        Ty::Int => match cell {
            ValueRef::Integer(i) => Ok(Value::Int(i)),
            ValueRef::Real(f) if f.fract() != 0.0 || f.is_nan() => Err(format!(
                "column `{column}` holds {}, which is not a whole number for an `Int`",
                shown_cell(cell)
            )),
            ValueRef::Real(f)
                if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&f) =>
            {
                Err(format!(
                    "column `{column}` holds {}, which is out of range for an `Int`",
                    shown_cell(cell)
                ))
            }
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
            ValueRef::Real(_) => Err(format!(
                "column `{column}` holds the REAL {}, which is not exact for a `Decimal`; declare the column TEXT and bind the `Decimal` as a parameter",
                shown_cell(cell)
            )),
            other => Err(format!("expected Decimal SQL cell, got {other:?}")),
        },
        Ty::BigInt => match cell {
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                parse_big_int(s)
                    .map(|n| Value::BigInt(Arc::new(n)))
                    .ok_or_else(|| format!("cannot parse `{s}` as BigInt"))
            }
            ValueRef::Integer(i) => Ok(Value::BigInt(Arc::new(BigInt::from(i)))),
            other => Err(format!("expected BigInt SQL cell, got {other:?}")),
        },
        Ty::Bool => match cell {
            ValueRef::Integer(0) => Ok(Value::Bool(false)),
            ValueRef::Integer(1) => Ok(Value::Bool(true)),
            ValueRef::Text(b) => {
                let text = String::from_utf8_lossy(b);
                let text = text.trim();
                if text == "1" || text.eq_ignore_ascii_case("true") {
                    Ok(Value::Bool(true))
                } else if text == "0" || text.eq_ignore_ascii_case("false") {
                    Ok(Value::Bool(false))
                } else {
                    Err(bool_err(column, cell))
                }
            }
            other => Err(bool_err(column, other)),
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
            ValueRef::Integer(i) => Ok(instant_of_unix(i)),
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                parse_iso_instant(s)
                    .map(Value::DateTime)
                    .ok_or_else(|| format!("cannot parse `{s}` as DateTime"))
            }
            other => Err(format!("expected DateTime SQL cell, got {other:?}")),
        },
        Ty::Duration => match cell {
            ValueRef::Integer(i) => Ok(Value::Duration(i)),
            other => Err(format!(
                "expected Duration SQL cell (an INTEGER of nanoseconds), got {other:?}"
            )),
        },
        Ty::Date => match cell {
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                let parsed = s
                    .trim()
                    .split('-')
                    .map(str::parse)
                    .collect::<Result<Vec<i64>, _>>();
                match parsed.as_deref() {
                    Ok([year, month, day]) => rsc_vm::time::date_from_parts(*year, *month, *day),
                    _ => None,
                }
                .map(Value::Date)
                .ok_or_else(|| format!("cannot parse `{s}` as Date, expected `YYYY-MM-DD`"))
            }
            other => Err(format!(
                "expected Date SQL cell (TEXT `YYYY-MM-DD`), got {other:?}"
            )),
        },
        Ty::Zone => match cell {
            ValueRef::Text(b) => {
                let s = std::str::from_utf8(b).map_err(|e| e.to_string())?;
                rsc_vm::time::zone_named(s)
                    .map(Value::Zone)
                    .ok_or_else(|| format!("unknown time zone `{s}`"))
            }
            other => Err(format!("expected time zone SQL cell (TEXT), got {other:?}")),
        },
        Ty::Enum { name, .. } => enum_from_cell(cell, name, column, program),
        other => Err(format!("cannot decode SQL cell into `{}`", other.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::SqlState;

    fn database_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rsc_sql_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("app.db")
    }

    #[test]
    fn a_file_database_is_not_created_while_no_sql_runs() {
        let file = database_file("unused");

        let _database = SqlState::open_file(&file).unwrap();

        assert!(!file.exists());
    }

    #[test]
    fn a_file_database_is_created_at_the_first_sql_call() {
        let file = database_file("used");
        let database = SqlState::open_file(&file).unwrap();

        database
            .execute_batch("CREATE TABLE t (id INTEGER)")
            .unwrap();

        assert!(file.exists());
    }
}
