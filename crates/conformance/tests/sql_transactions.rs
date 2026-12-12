//! `Sql.transaction(body)`: `Ok` from the body commits, `Err` or a runtime
//! error rolls back, and no other caller writes into an open transaction.

use rsc_conformance::{call_on_one_database, check_source, run_source, run_test_source};

/// What `main()` prints: the `rows` left in table `item` after `body` ran
/// inside a function with `!Sql`, or the `Err` it returned first.
fn run(body: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/sql::{{Sql, Error}}

fn body() -> Result<(), Error> !Sql {{
    Sql.execute("CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")?
{body}
    Ok(())
}}

pub fn main() !Sql {{
    match body() {{
        Ok(_) => {{}}
        Err(error) => println("Err: ${{error.message}}"),
    }}
    match Sql.query<String>("SELECT name FROM item ORDER BY id") {{
        Ok(names) => println("rows: ${{names}}"),
        Err(error) => println("Err: ${{error.message}}"),
    }}
}}
"#
    ))
}

#[test]
fn ok_from_the_body_commits() {
    let printed = run(r#"
    let _ = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["a"])
    })?
"#);

    assert_eq!(printed, Ok("rows: [\"a\"]".to_string()));
}

#[test]
fn err_from_the_body_rolls_back() {
    let printed = run(r#"
    let outcome: Result<Int, Error> = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["a"])?
        Err(Error { message: "stop" })
    })
    match outcome {
        Ok(_) => println("Ok"),
        Err(error) => println("Err: ${error.message}"),
    }
"#);

    assert_eq!(printed, Ok("Err: stop\nrows: []".to_string()));
}

#[test]
fn question_mark_in_the_body_rolls_back() {
    let printed = run(r#"
    let _ = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["a"])?
        Sql.execute("INSERT INTO missing (name) VALUES (?)", ["b"])
    })?
"#);

    assert_eq!(
        printed,
        Ok("Err: no such table: missing\nrows: []".to_string())
    );
}

#[test]
fn the_value_of_the_body_is_the_value_of_the_transaction() {
    let printed = run(r#"
    let id = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["a"])?
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["b"])?
        let ids = Sql.query<Int>("SELECT last_insert_rowid()")?
        Ok(ids[0] ?? 0)
    })?
    println("id: ${id}")
"#);

    assert_eq!(printed, Ok("id: 2\nrows: [\"a\", \"b\"]".to_string()));
}

#[test]
fn nested_transaction_is_an_err_and_the_outer_one_still_commits() {
    let printed = run(r#"
    let _ = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["outer"])?
        let inner = Sql.transaction(fn() {
            Sql.execute("INSERT INTO item (name) VALUES (?)", ["inner"])
        })
        match inner {
            Ok(_) => println("inner: Ok"),
            Err(error) => println("inner: ${error.message}"),
        }
        Ok(())
    })?
"#);

    assert_eq!(
        printed,
        Ok("inner: `Sql.transaction` is already open; call the inner work directly\nrows: [\"outer\"]"
            .to_string())
    );
}

#[test]
fn execute_batch_inside_the_body_is_atomic() {
    let printed = run(r#"
    let _ = Sql.transaction(fn() {
        Sql.execute_batch("INSERT INTO item (name) VALUES ('a'); INSERT INTO missing VALUES (1);")
    })?
"#);

    assert_eq!(
        printed,
        Ok("Err: no such table: missing\nrows: []".to_string())
    );
}

#[test]
fn failing_commit_is_an_err_and_rolls_back() {
    let printed = run(r#"
    Sql.execute_batch("PRAGMA foreign_keys = ON; CREATE TABLE child (parent_id INTEGER REFERENCES item (id) DEFERRABLE INITIALLY DEFERRED);")?
    let outcome = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["a"])?
        Sql.execute("INSERT INTO child (parent_id) VALUES (?)", [99])
    })
    match outcome {
        Ok(_) => println("Ok"),
        Err(error) => println("Err: ${error.message}"),
    }
    let _ = Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["b"])
    })?
"#);

    assert_eq!(
        printed,
        Ok("Err: FOREIGN KEY constraint failed\nrows: [\"b\"]".to_string())
    );
}

#[test]
fn concurrent_tasks_inside_the_body_are_part_of_the_transaction() {
    let printed = run(r#"
    let outcome: Result<(), Error> = Sql.transaction(fn() {
        let (a, b) = concurrent(
            Sql.execute("INSERT INTO item (name) VALUES (?)", ["a"]),
            Sql.execute("INSERT INTO item (name) VALUES (?)", ["b"]),
        )
        a?
        b?
        let names = Sql.query<String>("SELECT name FROM item ORDER BY name")?
        println("inside: ${names}")
        Err(Error { message: "stop" })
    })
    match outcome {
        Ok(_) => println("Ok"),
        Err(error) => println("Err: ${error.message}"),
    }
"#);

    assert_eq!(
        printed,
        Ok("inside: [\"a\", \"b\"]\nErr: stop\nrows: []".to_string())
    );
}

#[test]
fn effect_of_the_body_is_required_of_the_caller() {
    let errors = check_source(
        r#"use std/sql::{Sql, Error}
use std/clock::{Clock}

fn stamp() -> Result<Int, Error> !Sql {
    Sql.transaction(fn() {
        Ok(Clock.now().unix())
    })
}
"#,
    );

    assert_eq!(
        errors.first().map(|error| error.message.as_str()),
        Some("function `stamp` uses capability `Clock`, which requires `!Clock` in its signature")
    );
}

const SHARED: &str = r#"use std/sql::{Sql, Error}

pub fn setup() -> Result<(), Error> !Sql {
    Sql.execute("CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")?
    Ok(())
}

pub fn names() -> Result<List<String>, Error> !Sql {
    Sql.query<String>("SELECT name FROM item ORDER BY id")
}

pub fn fail_inside() -> Result<(), Error> !Sql {
    Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["lost"])?
        let _ = 10 / zero()
        Ok(())
    })
}

fn zero() -> Int {
    0
}

pub fn commit_after() -> Result<Int, Error> !Sql {
    Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["kept"])
    })
}

pub fn slow_rollback() -> Result<(), Error> !Sql {
    Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["tx"])?
        var spins = 0
        for _ in 0..200000 {
            spins += 1
        }
        Err(Error { message: "stop after ${spins}" })
    })
}

pub fn many_inserts() -> Result<(), Error> !Sql {
    for _ in 0..50 {
        Sql.execute("INSERT INTO item (name) VALUES (?)", ["plain"])?
    }
    Ok(())
}

pub fn plain_count() -> Result<Int, Error> !Sql {
    let counts = Sql.query<Int>("SELECT count(*) FROM item WHERE name = 'plain'")?
    Ok(counts[0] ?? 0)
}
"#;

#[test]
fn runtime_error_inside_the_body_rolls_back_and_frees_the_database() {
    let answers = call_on_one_database(
        SHARED,
        &[&["setup"], &["fail_inside"], &["commit_after"], &["names"]],
    );

    assert_eq!(
        answers[1..],
        [
            Err("division by zero".to_string()),
            Ok("Ok(1)".to_string()),
            Ok("Ok([\"kept\"])".to_string())
        ]
    );
}

#[test]
fn another_caller_does_not_write_into_an_open_transaction() {
    let answers = call_on_one_database(
        SHARED,
        &[
            &["setup"],
            &["slow_rollback", "many_inserts"],
            &["plain_count"],
        ],
    );

    assert_eq!(answers.last(), Some(&Ok("Ok(50)".to_string())));
}

#[test]
fn mocked_transaction_runs_the_body_against_the_mock() {
    let printed = run_test_source(
        r#"use std/sql::{Sql, Error}
use std/list

fn add(name: String) -> Result<Int, Error> !Sql {
    Sql.transaction(fn() {
        Sql.execute("INSERT INTO item (name) VALUES (?)", [name])
    })
}

test "the body runs against the arms" {
    var statements: List<String> = []
    mock Sql {
        execute(sql, _) => {
            statements.push(sql)
            Ok(7)
        }
    } in {
        assert_eq(add("a")?, 7)
    }
    assert_eq(statements.len(), 1)
}
"#,
    );

    assert_eq!(printed, Ok(String::new()));
}

#[test]
fn nested_transaction_under_a_mock_is_the_same_err() {
    let printed = run_test_source(
        r#"use std/sql::{Sql, Error}

fn nested() -> Result<Int, Error> !Sql {
    Sql.transaction(fn() {
        Sql.transaction(fn() {
            Sql.execute("DELETE FROM item")
        })
    })
}

test "nesting is an Err" {
    mock Sql {
        execute(_, _) => Ok(1),
    } in {
        match nested() {
            Ok(_) => assert(false),
            Err(error) => println(error.message),
        }
    }
}
"#,
    );

    assert_eq!(
        printed,
        Ok("`Sql.transaction` is already open; call the inner work directly".to_string())
    );
}

#[test]
fn mock_arm_for_transaction_is_a_compile_error() {
    let errors = check_source(
        r#"use std/sql::{Sql, Error}

test "transaction is not an arm" {
    mock Sql {
        transaction(_) => Ok(1),
    } in {
        assert(true)
    }
}
"#,
    );

    assert_eq!(
        errors.first().map(|error| error.message.as_str()),
        Some(
            "`transaction` is not an arm of `mock Sql`: the body runs against the arms of the methods it calls"
        )
    );
}

#[test]
fn transaction_of_another_capability_is_an_ordinary_method() {
    let printed = run_test_source(
        r#"pub capability Bank {
    fn transaction(body: fn() -> Int) -> Int
}

fn transfer() -> Int !Bank {
    Bank.transaction(fn() {
        println("body ran")
        1
    })
}

test "the arm answers the call" {
    mock Bank {
        transaction(_) => 42,
    } in {
        assert_eq(transfer(), 42)
    }
}
"#,
    );

    assert_eq!(printed, Ok(String::new()));
}
