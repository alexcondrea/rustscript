//! `requires` lines on the methods of a capability and of an interface: the
//! conditions belong to the declaration, so they hold for every code that
//! answers the call, a `mock` arm and every `impl` of the interface included.

use rsc_conformance::{ProjectFixture, RepositoryProject, check_source, run_source};

const APP: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn helps(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.help.unwrap_or_default())
        .collect()
}

fn tests_of(source: &str) -> Result<Vec<(String, Option<String>)>, String> {
    ProjectFixture::new(&[("app/rsc.toml", APP), ("app/src/main.rsx", source)]).run_tests()
}

const STORE: &str = "capability Store {\n    fn save(key: String) -> Int\n        requires key != \"\" else \"a key names the entry\"\n}\n";

#[test]
fn capability_call_with_a_constant_that_breaks_a_condition_is_an_error_at_the_call() {
    let source =
        format!("{STORE}\npub fn main() !Store {{\n    println(\"${{Store.save(\"\")}}\")\n}}\n");

    assert_eq!(
        (messages(&source), helps(&source)),
        (
            vec!["`Store.save` requires `key != \"\"`".to_string()],
            vec!["a key names the entry".to_string()]
        )
    );
}

#[test]
fn capability_call_with_a_variable_fails_when_it_runs_before_anything_answers() {
    let source = format!(
        "{STORE}\npub fn main() !Store {{\n    let key = \"\"\n    println(\"${{Store.save(key)}}\")\n}}\n"
    );

    assert_eq!(
        run_source(&source),
        Err("`Store.save` requires `key != \"\"`: a key names the entry".to_string())
    );
}

#[test]
fn capability_condition_that_reads_something_but_a_parameter_is_an_error_at_the_declaration() {
    let source = "capability Store {\n    fn save(key: String) -> Int\n        requires limit > 0 else \"a limit\"\n}\n";

    assert_eq!(
        messages(source),
        vec![
            "a `requires` condition can read only the parameters of `save`: `limit` is not one"
                .to_string()
        ]
    );
}

#[test]
fn mock_arm_is_not_reached_when_the_argument_breaks_a_condition() {
    let source = format!(
        "{STORE}\ntest \"a bad key never reaches the arm\" {{\n    var reached = 0\n    let key = \"\"\n    mock Store {{\n        save(_key) => {{\n            reached += 1\n            1\n        }}\n    }} in {{\n        let _ = Store.save(key)\n    }}\n}}\n"
    );

    assert_eq!(
        tests_of(&source),
        Ok(vec![(
            "a bad key never reaches the arm".to_string(),
            Some("`Store.save` requires `key != \"\"`: a key names the entry".to_string())
        )])
    );
}

#[test]
fn mock_arm_does_not_run_for_the_bad_call_and_runs_for_a_good_one() {
    let source = format!(
        "{STORE}\ntest \"the arm counts only the calls that pass\" {{\n    var reached = 0\n    mock Store {{\n        save(_key) => {{\n            reached += 1\n            1\n        }}\n    }} in {{\n        let _ = Store.save(\"a\")\n        let _ = Store.save(\"b\")\n    }}\n    assert_eq(reached, 2)\n}}\n"
    );

    assert_eq!(
        tests_of(&source),
        Ok(vec![(
            "the arm counts only the calls that pass".to_string(),
            None
        )])
    );
}

#[test]
fn mock_arm_with_its_own_requires_is_an_error() {
    let source = format!(
        "{STORE}\ntest \"an arm decides nothing\" {{\n    mock Store {{\n        save(key) requires key != \"x\" else \"not x\" => 1\n    }} in {{\n        let _ = Store.save(\"a\")\n    }}\n}}\n"
    );

    assert_eq!(
        messages(&source),
        vec!["the conditions of `save` come from capability `Store`".to_string()]
    );
}

#[test]
fn contract_of_a_leaf_declares_a_condition_on_a_capability_method() {
    let project = RepositoryProject::with_leafs("shop_app");

    assert_eq!(
        project.call("sell_nothing"),
        Err("`Stock.take` requires `count > 0`: a sale takes at least one piece".to_string())
    );
}
