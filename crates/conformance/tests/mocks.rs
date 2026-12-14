//! A `mock` handler shares the variables of the function the `mock` is
//! written in: what a handler changes is seen by the next call, by the block
//! after `in`, and after the `mock`. Counting and recording calls is what a
//! test needs a handler for.

use rsc_conformance::{check_source, run_source, run_test_source};

fn run(body: &str) -> Result<String, String> {
    let source = format!(
        r#"use std/sql::{{Sql, Error}}
use std/list

fn write(statement: String) -> Result<Int, Error> !Sql {{
    Sql.execute(statement)
}}

fn refuse(statement: String) -> Result<Int, Error> {{
    if statement == "bad" {{
        Err(Error {{ message: "refused" }})
    }} else {{
        Ok(1)
    }}
}}

fn rows(written: Result<Int, Error>) -> Int {{
    match written {{
        Ok(count) => count,
        Err(_) => 0,
    }}
}}

pub struct Tally {{ pub writes: Int, pub last: String }}

test "report" {{
    let text = {{
{body}
    }}
    println(text)
}}
"#
    );
    run_test_source(&source)
}

#[test]
fn handler_counts_calls_made_from_two_concurrent_tasks() {
    let output = run(r#"
    var calls = 0
    mock Sql {
        execute(_sql, _params) => {
            calls += 1
            Ok(1)
        }
    } in {
        let _ = concurrent(write("a"), write("b"))
    }
    "${calls}"
"#);

    assert_eq!(output, Ok("2".to_string()));
}

#[test]
fn handler_that_answers_with_an_error_keeps_what_it_changed() {
    let output = run(r#"
    var attempts = 0
    mock Sql {
        execute(sql, _params) => {
            attempts += 1
            refuse(sql)
        }
    } in {
        let _ = write("bad")
        let _ = write("good")
    }
    "${attempts}"
"#);

    assert_eq!(output, Ok("2".to_string()));
}

#[test]
fn handler_changes_a_field_and_a_map_of_the_enclosing_function() {
    let output = run(r#"
    var tally = Tally { writes: 0, last: "" }
    var per_statement: Map<String, Int> = {}
    mock Sql {
        execute(sql, _params) => {
            tally.writes += 1
            tally.last = sql
            per_statement[sql] = (per_statement[sql] ?? 0) + 1
            Ok(1)
        }
    } in {
        let _ = write("a")
        let _ = write("b")
        let _ = write("a")
    }
    "${tally.writes} ${tally.last} ${per_statement["a"] ?? 0} ${per_statement["b"] ?? 0}"
"#);

    assert_eq!(output, Ok("3 a 2 1".to_string()));
}

#[test]
fn mock_written_in_a_loop_keeps_counting_in_the_same_variable() {
    let output = run(r#"
    var calls = 0
    for round in 0..3 {
        mock Sql {
            execute(_sql, _params) => {
                calls += 1
                Ok(round)
            }
        } in {
            let _ = write("a")
        }
    }
    "${calls}"
"#);

    assert_eq!(output, Ok("3".to_string()));
}

#[test]
fn handler_called_inside_a_list_method_is_seen_by_the_block() {
    let output = run(r#"
    var calls = 0
    mock Sql {
        execute(_sql, _params) => {
            calls += 1
            Ok(calls)
        }
    } in {
        let seen = ["a", "b", "c"].fold(0, fn(sum, statement) { sum + rows(write(statement)) })
        "${seen} ${calls}"
    }
"#);

    assert_eq!(output, Ok("6 3".to_string()));
}

#[test]
fn assignment_from_a_call_wins_over_what_the_handler_wrote() {
    let output = run(r#"
    var value = 0
    mock Sql {
        execute(_sql, _params) => {
            value = 7
            Ok(40)
        }
    } in {
        value = rows(write("a"))
    }
    "${value}"
"#);

    assert_eq!(output, Ok("40".to_string()));
}

#[test]
fn handler_cannot_change_a_let_of_the_enclosing_function() {
    let source = r#"use std/sql::{Sql, Error}

test "demo" {
    let calls = 0
    mock Sql {
        execute(_sql, _params) => {
            calls += 1
            Ok(1)
        }
    } in {
        assert_eq(calls, 0)
    }
}
"#;

    let messages: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();

    assert_eq!(messages.len(), 1, "{messages:?}");
}

fn arm_errors(arm_body: &str) -> Vec<(String, String)> {
    let source = format!(
        r#"use std/sql::{{Sql, Error}}

fn write(statement: String) -> Result<Int, Error> !Sql {{
    Sql.execute(statement)
}}

test "demo" {{
    mock Sql {{
        execute(_sql, _params) => {{
{arm_body}
        }}
    }} in {{
        let _ = write("a")
    }}
}}
"#
    );
    check_source(&source)
        .into_iter()
        .map(|d| (d.message, d.help.unwrap_or_default()))
        .collect()
}

const ARM_HELP: &str =
    "the last expression of the arm is its result: write it without `return` or `?`";

#[test]
fn return_in_a_mock_arm_is_one_error() {
    assert_eq!(
        arm_errors("            return Ok(1)")[0],
        (
            "`return` in a `mock` arm leaves the function that calls the mock, not the arm"
                .to_string(),
            ARM_HELP.to_string()
        )
    );
}

#[test]
fn question_mark_in_a_mock_arm_is_one_error() {
    assert_eq!(
        arm_errors("            let n = Ok(1)?\n            Ok(n)"),
        vec![(
            "`?` in a `mock` arm leaves the function that calls the mock, not the arm".to_string(),
            ARM_HELP.to_string()
        )]
    );
}

#[test]
fn return_in_a_closure_inside_a_mock_arm_is_fine() {
    assert_eq!(
        arm_errors(
            "            let pick = fn(n: Int) -> Int {\n                if n > 5 {\n                    return 5\n                }\n                n\n            }\n            Ok(pick(1))"
        ),
        Vec::new()
    );
}

const SAVE_WITH_PARTIAL_MOCK: &str = r#"use std/fs::{Fs, Error}

fn save(path: String) -> Result<(), Error> !Fs {
    if Fs.exists(path) {
        Fs.write_text(path, "real write from a test")
    } else {
        Ok(())
    }
}

test "only exists is mocked" {
    let path = "PATH"
    let saved = mock Fs { exists(_p) => true } in { save(path) }
    assert_eq(saved, Ok(()))
}
"#;

#[test]
fn method_a_mock_leaves_out_fails_the_test() {
    let path = std::env::temp_dir().join(format!("rsc_partial_mock_{}.txt", std::process::id()));
    let source = SAVE_WITH_PARTIAL_MOCK.replace("PATH", &path.display().to_string());

    assert_eq!(
        run_test_source(&source),
        Err("`Fs.write_text` is not mocked in this `mock Fs`; add an arm `write_text(...) => ...` to it".into())
    );
}

#[test]
fn method_a_mock_leaves_out_does_not_run_for_real() {
    let path =
        std::env::temp_dir().join(format!("rsc_partial_mock_real_{}.txt", std::process::id()));
    let source = SAVE_WITH_PARTIAL_MOCK.replace("PATH", &path.display().to_string());

    let _ = run_test_source(&source);

    assert!(!path.exists());
}

#[test]
fn method_of_an_outer_mock_answers_inside_an_inner_mock() {
    let source = r#"use std/sql::{Sql, Error}

fn both() -> Result<Int, Error> !Sql {
    let _ = Sql.execute("DELETE FROM a")?
    let rows = Sql.query<Int>("SELECT 1")?
    Ok(rows.len())
}

test "nested" {
    let found = mock Sql { query(_s, _p) => Ok([1, 2]) } in {
        let label = "rows"
        let counted = mock Sql { execute(_s, _p) => Ok(0) } in { both() }
        "${label} ${counted}"
    }
    println(found)
}
"#;

    assert_eq!(run_test_source(source), Ok("rows Ok(2)".into()));
}

#[test]
fn functions_of_a_module_run_inside_a_mock_of_its_capability() {
    let source = r#"use std/http::{Http, Response, Error}

fn fetch() -> Result<Response, Error> !Http {
    Http.get("http://example.invalid")
}

test "functions stay real" {
    let status = mock Http { get(_u, _h, _t) => Ok(http::text("x", 201)) } in {
        match fetch() {
            Ok(res) => res.status,
            Err(_) => 0,
        }
    }
    println("${status} ${http::json(1).status}")
}
"#;

    assert_eq!(run_test_source(source), Ok("201 200".into()));
}

#[test]
fn mock_arm_answer_of_the_wrong_type_for_a_generic_method_fails_at_the_call() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Degree { pub code: String }

fn first_code() -> Result<String, Error> !Sql {
    let rows = Sql.query<Degree>("SELECT code FROM degree")?
    let Some(degree) = rows[0] else { return Ok("none") }
    Ok(degree.code)
}

test "ints for a struct query" {
    let code = mock Sql { query(_s, _p) => Ok([1, 2]) } in { first_code() }
    assert_eq(code, Ok("x"))
}
"#;

    assert_eq!(
        run_test_source(source),
        Err("the `mock Sql` arm `query` answered `Ok([1, 2])`, but this call expects `Result<List<Degree>, Error>`; answer with a value of that type".into())
    );
}

#[test]
fn mock_arm_answer_of_the_right_type_for_a_generic_method_passes() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Degree { pub code: String }

fn first_code() -> Result<String, Error> !Sql {
    let rows = Sql.query<Degree>("SELECT code FROM degree")?
    let Some(degree) = rows[0] else { return Ok("none") }
    Ok(degree.code)
}

test "a struct for a struct query" {
    let code = mock Sql { query(_s, _p) => Ok([Degree { code: "x" }]) } in { first_code() }
    println("${code}")
}
"#;

    assert_eq!(run_test_source(source), Ok("Ok(\"x\")".into()));
}

#[test]
fn a_mocked_env_exit_hands_its_status_to_the_test() {
    let source = r#"use std/env::{Env}

fn finish(ok: Bool) !Env {
    if !ok {
        Env.exit(2)
    }
}

test "status" {
    var status = 0
    mock Env {
        exit(code) => {
            status = code
        }
    } in {
        finish(false)
    }
    println("${status}")
}
"#;

    assert_eq!(run_test_source(source), Ok("2".to_string()));
}

#[test]
fn a_mocked_env_answers_who_runs_the_program_and_where() {
    let source = r#"use std/env::{Env, Error, ErrorKind}

fn greeting() -> Result<String, Error> !Env {
    Ok("${Env.user_name()?}@${Env.hostname()?}:${Env.home_dir()?}")
}

test "who" {
    mock Env {
        user_name() => Ok("ada"),
        hostname() => Ok("build-1"),
        home_dir() => Err(Error { message: "no home", kind: ErrorKind::NotFound }),
    } in {
        println("${greeting()}")
    }
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok(
            "Err(Error { message: \"no home\", kind: ErrorKind::NotFound, cause: None })"
                .to_string()
        )
    );
}

#[test]
fn a_mocked_env_answers_the_numeric_ids_of_the_user() {
    let source = r#"use std/env::{Env, Error, ErrorKind}

fn owner() -> Result<String, Error> !Env {
    Ok("${Env.user_id()?}:${Env.group_id()?}")
}

test "ids" {
    mock Env {
        user_id() => Ok(501),
        group_id() => Err(Error { message: "no groups here", kind: ErrorKind::NotFound }),
    } in {
        println("${owner()}")
    }
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok(
            "Err(Error { message: \"no groups here\", kind: ErrorKind::NotFound, cause: None })"
                .to_string()
        )
    );
}

#[cfg(unix)]
#[test]
fn env_answers_the_ids_id_gives() {
    let id = |flag: &str| {
        let out = std::process::Command::new("id").arg(flag).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    let source = r#"use std/env::{Env, Error}

fn main() -> Result<(), Error> !Env {
    println("${Env.user_id()?} ${Env.group_id()?}")
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok(format!("{} {}", id("-u"), id("-g"))));
}

#[test]
fn a_mocked_env_finds_users_and_groups() {
    let source = r#"use std/env::{Env, Error, ErrorKind, UserInfo, GroupInfo}

fn owner_of(id: Int) -> Result<String, Error> !Env {
    let user = Env.lookup_user_by_id(id)?
    let group = Env.lookup_group_by_id(user.group_id)?
    Ok("${user.name} (${user.full_name}) in ${group.name}, home ${user.home_dir}")
}

test "owner" {
    mock Env {
        lookup_user_by_id(id) => if id == 501 {
            Ok(UserInfo { name: "ada", id: 501, group_id: 20, full_name: "Ada L", home_dir: "/home/ada" })
        } else {
            Err(Error { message: "no user", kind: ErrorKind::NotFound })
        },
        lookup_group_by_id(id) => Ok(GroupInfo { name: "staff", id: id }),
    } in {
        println("${owner_of(501)}")
        println("${owner_of(7)}")
    }
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok(
            "Ok(\"ada (Ada L) in staff, home /home/ada\")\nErr(Error { message: \"no user\", kind: ErrorKind::NotFound, cause: None })"
                .to_string()
        )
    );
}

#[test]
fn a_mocked_env_answers_names_and_group_ids() {
    let source = r#"use std/env::{Env, Error, ErrorKind, UserInfo, GroupInfo}

use std/list

fn is_admin(name: String) -> Result<Bool, Error> !Env {
    let admin = Env.lookup_group("admin")?.id
    let me = Env.lookup_user(name)?
    Ok(Env.group_ids()?.contains(admin) && me.id == 501)
}

test "admin" {
    mock Env {
        lookup_group(name) => Ok(GroupInfo { name: name, id: 80 }),
        lookup_user(name) => Ok(UserInfo { name: name, id: 501, group_id: 20, full_name: "", home_dir: "/" }),
        group_ids() => Ok([20, 80]),
    } in {
        println("${is_admin("ada")}")
    }
    mock Env {
        lookup_group(_name) => Err(Error { message: "no group", kind: ErrorKind::NotFound }),
    } in {
        println("${is_admin("ada")}")
    }
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok(
            "Ok(true)\nErr(Error { message: \"no group\", kind: ErrorKind::NotFound, cause: None })"
                .to_string()
        )
    );
}

#[cfg(unix)]
fn id_says(flags: &[&str]) -> String {
    let out = std::process::Command::new("id")
        .args(flags)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[cfg(unix)]
#[test]
fn env_finds_the_user_and_group_id_gives() {
    let source = r#"use std/env::{Env, Error}

fn main() -> Result<(), Error> !Env {
    let me = Env.lookup_user_by_id(Env.user_id()?)?
    let group = Env.lookup_group_by_id(me.group_id)?
    println("${me.name} ${Env.lookup_user(me.name)?.id} ${group.name} ${Env.lookup_group(group.name)?.id}")
    Ok(())
}
"#;

    assert_eq!(
        run_source(source),
        Ok(format!(
            "{} {} {} {}",
            id_says(&["-un"]),
            id_says(&["-u"]),
            id_says(&["-gn"]),
            id_says(&["-g"])
        ))
    );
}

#[cfg(unix)]
#[test]
fn env_lists_the_groups_id_gives() {
    let source = r#"use std/env::{Env, Error}
use std/list

fn main() -> Result<(), Error> !Env {
    var shown: List<String> = []
    for id in Env.group_ids()?.sort_by_key(fn(id) { id }) {
        shown = shown + ["${id}"]
    }
    println(shown.join(" "))
    Ok(())
}
"#;

    let mut expected: Vec<i64> = id_says(&["-G"])
        .split_whitespace()
        .map(|id| id.parse().unwrap())
        .collect();
    expected.sort_unstable();
    expected.dedup();
    let expected: Vec<String> = expected.iter().map(i64::to_string).collect();

    assert_eq!(run_source(source), Ok(expected.join(" ")));
}

#[cfg(unix)]
#[test]
fn env_does_not_find_an_unknown_user_or_group() {
    let source = r#"use std/env::{Env, Error}

fn main() -> Result<(), Error> !Env {
    let users = [Env.lookup_user("no-such-user-rsc"), Env.lookup_user_by_id(4000000000)]
    let groups = [Env.lookup_group("no-such-group-rsc"), Env.lookup_group_by_id(-1)]
    for found in users {
        match found {
            Ok(user) => println("found ${user.name}"),
            Err(e) => println("${e.kind}"),
        }
    }
    for found in groups {
        match found {
            Ok(group) => println("found ${group.name}"),
            Err(e) => println("${e.kind}"),
        }
    }
    Ok(())
}
"#;

    assert_eq!(
        run_source(source),
        Ok(["ErrorKind::NotFound"; 4].join("\n"))
    );
}
