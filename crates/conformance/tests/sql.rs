//! What `Sql` does against SQLite: one statement per `Sql.execute`, several
//! with `Sql.execute_batch`, and a cell that becomes a value only when the
//! value is exact.

use rsc_conformance::{run_source, run_test_source};

/// What `main()` prints when its body runs inside a function with `!Sql`.
fn run(body: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/sql::{{Sql, Error}}
use std/list

pub enum Status {{ Active, Archived }}

pub struct Item {{
    pub id: Int,
    pub status: Status = Status::Archived,
}}

pub struct Price {{ pub price: Decimal }}
pub struct Count {{ pub n: Int }}
pub struct Flag {{ pub flag: Bool }}

fn body() -> Result<(), Error> !Sql {{
{body}
    Ok(())
}}

pub fn main() !Sql {{
    match body() {{
        Ok(_) => {{}}
        Err(error) => println("Err: ${{error.message}}"),
    }}
}}
"#
    ))
}

#[test]
fn execute_refuses_more_than_one_statement() {
    let printed = run(r#"
    let _ = Sql.execute("CREATE TABLE a (x INTEGER); CREATE TABLE b (x INTEGER)")?
"#);

    assert_eq!(
        printed,
        Ok(
            "Err: `Sql.execute` runs one statement; run several with `Sql.execute_batch(sql)`"
                .to_string()
        )
    );
}

#[test]
fn execute_runs_nothing_of_sql_with_more_than_one_statement() {
    let printed = run(r#"
    let _ = Sql.execute("CREATE TABLE a (x INTEGER); CREATE TABLE b (x INTEGER)")
    let rows = Sql.query<Int>("SELECT count(*) FROM sqlite_master")?
    println("${rows}")
"#);

    assert_eq!(printed, Ok("[0]".to_string()));
}

#[test]
fn execute_accepts_a_trailing_semicolon_and_comment() {
    let printed = run(r#"
    let changed = Sql.execute("CREATE TABLE a (x INTEGER);  -- the table
")?
    println("${changed}")
"#);

    assert_eq!(printed, Ok("0".to_string()));
}

#[test]
fn execute_batch_runs_every_statement() {
    let printed = run(r#"
    Sql.execute_batch("CREATE TABLE a (x INTEGER); INSERT INTO a VALUES (1); INSERT INTO a VALUES (2);")?
    let rows = Sql.query<Int>("SELECT x FROM a ORDER BY x")?
    println("${rows}")
"#);

    assert_eq!(printed, Ok("[1, 2]".to_string()));
}

#[test]
fn execute_batch_error_is_an_err() {
    let printed = run(r#"
    Sql.execute_batch("CREATE TABLE a (x INTEGER); INSERT INTO missing VALUES (1)")?
"#);

    assert_eq!(printed, Ok("Err: no such table: missing".to_string()));
}

#[test]
fn execute_batch_is_mocked_like_every_method() {
    let printed = run_test_source(
        r#"use std/sql::{Sql, Error}
use std/list

fn setup() -> Result<(), Error> !Sql {
    Sql.execute_batch("CREATE TABLE a (x INTEGER); CREATE TABLE b (x INTEGER)")
}

test "setup runs one batch" {
    var batches: List<String> = []
    mock Sql {
        execute_batch(sql) => {
            batches.push(sql)
            Ok(())
        }
    } in {
        setup()?
    }
    assert_eq(batches.len(), 1)
}
"#,
    );

    assert_eq!(printed, Ok(String::new()));
}

#[test]
fn decimal_parameter_is_stored_as_text() {
    let printed = run(r#"
    let _ = Sql.execute("CREATE TABLE p (price)")?
    let _ = Sql.execute("INSERT INTO p VALUES (?)", [1.10d])?
    let kinds = Sql.query<String>("SELECT typeof(price) FROM p")?
    for row in Sql.query<Price>("SELECT price FROM p")? {
        println("${kinds} ${row.price}")
    }
"#);

    assert_eq!(printed, Ok("[\"text\"] 1.10".to_string()));
}

#[test]
fn decimal_from_a_real_cell_is_an_err() {
    let printed = run(r#"
    let _ = Sql.execute("CREATE TABLE p (price REAL)")?
    let _ = Sql.execute("INSERT INTO p VALUES (0.1)")?
    let _ = Sql.query<Price>("SELECT price FROM p")?
"#);

    assert_eq!(
        printed,
        Ok("Err: column `price` holds the REAL 0.1, which is not exact for a `Decimal`; declare the column TEXT and bind the `Decimal` as a parameter".to_string())
    );
}

#[test]
fn int_from_a_whole_real_cell_is_the_int() {
    let printed = run(r#"
    for row in Sql.query<Count>("SELECT 2.0 AS n")? {
        println("${row.n}")
    }
"#);

    assert_eq!(printed, Ok("2".to_string()));
}

#[test]
fn int_from_a_fractional_real_cell_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Count>("SELECT 2.5 AS n")?
"#);

    assert_eq!(
        printed,
        Ok("Err: column `n` holds 2.5, which is not a whole number for an `Int`".to_string())
    );
}

#[test]
fn int_from_a_real_cell_out_of_range_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Count>("SELECT 1e30 AS n")?
"#);

    assert_eq!(
        printed,
        Ok(
            "Err: column `n` holds 1000000000000000000000000000000, which is out of range for an `Int`"
                .to_string()
        )
    );
}

#[test]
fn bool_reads_zero_one_and_true_false_in_any_case() {
    let printed = run(r#"
    let rows = Sql.query<Flag>("SELECT 1 AS flag UNION ALL SELECT 0 UNION ALL SELECT 'TRUE' UNION ALL SELECT 'false' UNION ALL SELECT '1'")?
    let flags = for row in rows { "${row.flag}" }
    println(flags.join(","))
"#);

    assert_eq!(printed, Ok("true,false,true,false,true".to_string()));
}

#[test]
fn bool_from_another_integer_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Flag>("SELECT 2 AS flag")?
"#);

    assert_eq!(
        printed,
        Ok("Err: column `flag` holds 2, which is not a `Bool`; store 0 or 1, or the text \"true\" or \"false\"".to_string())
    );
}

#[test]
fn bool_from_other_text_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Flag>("SELECT 'yes' AS flag")?
"#);

    assert_eq!(
        printed,
        Ok("Err: column `flag` holds \"yes\", which is not a `Bool`; store 0 or 1, or the text \"true\" or \"false\"".to_string())
    );
}

#[test]
fn null_column_for_a_field_with_a_default_is_the_default() {
    let printed = run(r#"
    for row in Sql.query<Item>("SELECT 1 AS id, NULL AS status")? {
        println("${row.status}")
    }
"#);

    assert_eq!(printed, Ok("Status::Archived".to_string()));
}
