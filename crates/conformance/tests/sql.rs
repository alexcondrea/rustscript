//! What `Sql` does against SQLite: one statement per `Sql.execute`, several
//! with `Sql.execute_batch`, and a cell that becomes a value only when the
//! value is exact.

use rsc_conformance::{check_source, run_source, run_test_source};

/// What `main()` prints when its body runs inside a function with `!Sql`.
fn run(body: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/sql::{{Sql, Error}}
use std/list

pub enum Status {{ Draft, Active, Archived }}

pub struct Item {{
    pub id: Int,
    pub status: Status = Status::Archived,
}}

pub struct Tagged {{ pub id: Int, pub status: Status? }}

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

#[test]
fn enum_param_is_stored_as_the_variant_name() {
    let printed = run(r#"
    Sql.execute("CREATE TABLE items (id INTEGER, status TEXT)")?
    Sql.execute("INSERT INTO items (id, status) VALUES (?, ?)", [1, Status::Active])?
    let names = Sql.query<String>("SELECT status FROM items")?
    println(names.join(","))
"#);

    assert_eq!(printed, Ok("Active".to_string()));
}

#[test]
fn enum_field_is_read_back_from_its_variant_name() {
    let printed = run(r#"
    Sql.execute("CREATE TABLE items (id INTEGER, status TEXT)")?
    Sql.execute("INSERT INTO items (id, status) VALUES (?, ?)", [1, Status::Active])?
    for row in Sql.query<Item>("SELECT id, status FROM items")? {
        println("${row.status}")
    }
"#);

    assert_eq!(printed, Ok("Status::Active".to_string()));
}

#[test]
fn enum_param_filters_in_where() {
    let printed = run(r#"
    Sql.execute_batch("CREATE TABLE items (id INTEGER, status TEXT); INSERT INTO items VALUES (1, 'Active'); INSERT INTO items VALUES (2, 'Archived'); INSERT INTO items VALUES (3, 'Active');")?
    let ids = Sql.query<Int>("SELECT id FROM items WHERE status = ? ORDER BY id", [Status::Active])?
    println("${ids}")
"#);

    assert_eq!(printed, Ok("[1, 3]".to_string()));
}

#[test]
fn enum_row_type_reads_a_variant_name() {
    let printed = run(r#"
    let statuses = Sql.query<Status>("SELECT 'Archived'")?
    println("${statuses}")
"#);

    assert_eq!(printed, Ok("[Status::Archived]".to_string()));
}

#[test]
fn enum_from_unknown_text_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Item>("SELECT 1 AS id, 'actv' AS status")?
"#);

    assert_eq!(
        printed,
        Ok("Err: column `status`: `actv` is not a `Status` (Draft, Active, Archived)".to_string())
    );
}

#[test]
fn enum_from_text_in_another_case_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Item>("SELECT 1 AS id, 'active' AS status")?
"#);

    assert_eq!(
        printed,
        Ok(
            "Err: column `status`: `active` is not a `Status` (Draft, Active, Archived)"
                .to_string()
        )
    );
}

#[test]
fn enum_from_a_cell_that_is_not_text_is_an_err() {
    let printed = run(r#"
    let _ = Sql.query<Item>("SELECT 1 AS id, 2 AS status")?
"#);

    assert_eq!(
        printed,
        Ok("Err: column `status`: `2` is not a `Status` (Draft, Active, Archived)".to_string())
    );
}

#[test]
fn null_into_an_optional_enum_is_none() {
    let printed = run(r#"
    for row in Sql.query<Tagged>("SELECT 1 AS id, NULL AS status")? {
        println("${row.status}")
    }
"#);

    assert_eq!(printed, Ok("None".to_string()));
}

#[test]
fn text_into_an_optional_enum_is_the_variant() {
    let printed = run(r#"
    for row in Sql.query<Tagged>("SELECT 1 AS id, 'Draft' AS status")? {
        println("${row.status}")
    }
"#);

    assert_eq!(printed, Ok("Some(Status::Draft)".to_string()));
}

#[test]
fn enum_in_a_list_of_params_built_at_run_time() {
    let printed = run(r#"
    Sql.execute("CREATE TABLE items (id INTEGER, status TEXT)")?
    var params: List<SqlParam> = [7]
    params.push(Status::Archived)
    Sql.execute("INSERT INTO items (id, status) VALUES (?, ?)", params)?
    let names = Sql.query<String>("SELECT status FROM items WHERE id = 7")?
    println(names.join(","))
"#);

    assert_eq!(printed, Ok("Archived".to_string()));
}

#[test]
fn mocked_query_answers_rows_with_an_enum_field() {
    let printed = run_test_source(
        r#"use std/sql::{Sql, Error}

pub enum Status { Active, Archived }
pub struct Item { pub id: Int, pub status: Status }

fn active() -> Result<List<Item>, Error> !Sql {
    Sql.query<Item>("SELECT id, status FROM items WHERE status = ?", [Status::Active])
}

test "rows" {
    mock Sql {
        query(_sql, _params) => Ok([Item { id: 1, status: Status::Active }])
    } in {
        match active() {
            Ok(rows) => println("${rows[0]?.status}"),
            Err(error) => println(error.message),
        }
    }
}
"#,
    );

    assert_eq!(printed, Ok("Some(Status::Active)".to_string()));
}

const SHAPES: &str = r#"use std/sql::{Sql, Error}

pub enum Shape { Dot, Circle(Float) }
pub struct Drawing { pub id: Int, pub shape: Shape }
pub struct Sketch { pub id: Int, pub shape: Shape? }
"#;

fn first_error(body: &str) -> Option<(String, Option<String>)> {
    check_source(&format!("{SHAPES}{body}"))
        .into_iter()
        .next()
        .map(|error| (error.message, error.help))
}

#[test]
fn enum_with_data_as_a_param_is_a_compile_error() {
    let error = first_error(
        r#"
fn save() -> Result<Int, Error> !Sql {
    Sql.execute("INSERT INTO drawings (shape) VALUES (?)", [Shape::Dot])
}
"#,
    );

    assert_eq!(
        error,
        Some((
            "`Shape` is not a `SqlParam`: its variant `Circle` carries data".to_string(),
            Some("store the data in columns of its own, or map it to an enum whose variants carry no data".to_string())
        ))
    );
}

#[test]
fn enum_with_data_as_a_decoded_field_is_a_compile_error() {
    let error = first_error(
        r#"
fn load() -> Result<List<Drawing>, Error> !Sql {
    Sql.query<Drawing>("SELECT id, shape FROM drawings")
}
"#,
    );

    assert_eq!(
        error,
        Some((
            "field `Drawing.shape` cannot be read from SQL: `Shape` has the variant `Circle`, which carries data".to_string(),
            Some("store the data in columns of its own, or map it to an enum whose variants carry no data".to_string())
        ))
    );
}

#[test]
fn optional_enum_with_data_as_a_decoded_field_is_a_compile_error() {
    let error = first_error(
        r#"
fn load() -> Result<Sketch?, Error> !Sql {
    Sql.query_optional<Sketch>("SELECT id, shape FROM drawings")
}
"#,
    )
    .map(|(message, _)| message);

    assert_eq!(
        error,
        Some("field `Sketch.shape` cannot be read from SQL: `Shape` has the variant `Circle`, which carries data".to_string())
    );
}

#[test]
fn enum_with_data_as_the_row_type_is_a_compile_error() {
    let error = first_error(
        r#"
fn load() -> Result<List<Shape>, Error> !Sql {
    Sql.query<Shape>("SELECT shape FROM drawings")
}
"#,
    )
    .map(|(message, _)| message);

    assert_eq!(
        error,
        Some(
            "`Shape` cannot be read from SQL: it has the variant `Circle`, which carries data"
                .to_string()
        )
    );
}

#[test]
fn enum_with_data_in_an_inferred_row_type_is_a_compile_error() {
    let error = first_error(
        r#"
fn load() -> Result<List<Drawing>, Error> !Sql {
    let rows: List<Drawing> = Sql.query("SELECT id, shape FROM drawings")?
    Ok(rows)
}
"#,
    )
    .map(|(message, _)| message);

    assert_eq!(
        error,
        Some("field `Drawing.shape` cannot be read from SQL: `Shape` has the variant `Circle`, which carries data".to_string())
    );
}

#[test]
fn sql_reads_a_time_with_an_offset_as_utc() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Booking { pub at: DateTime }

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE booking (at TEXT)")?
    let _ = Sql.execute("INSERT INTO booking VALUES ('2026-11-28T09:30:00-05:30')")?
    let rows: List<Booking> = Sql.query("SELECT at FROM booking")?
    for row in rows {
        println("${row.at}")
    }
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok("2026-11-28T15:00:00Z".into()));
}

#[test]
fn sql_missing_column_of_an_optional_field_with_a_default_gets_the_default() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Person { pub name: String, pub age: Int? = Some(3) }

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE person (name TEXT, age INTEGER)")?
    let _ = Sql.execute("INSERT INTO person VALUES ('a', NULL)")?
    let missing: List<Person> = Sql.query("SELECT name FROM person")?
    let null: List<Person> = Sql.query("SELECT name, age FROM person")?
    for row in missing {
        println("${row.age ?? 0}")
    }
    for row in null {
        println("${row.age ?? 0}")
    }
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok("3\n0".into()));
}
