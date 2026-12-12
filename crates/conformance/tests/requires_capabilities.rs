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
        "{STORE}\npub fn main() !Store {{\n    var key = \"\"\n    println(\"${{Store.save(key)}}\")\n}}\n"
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
            "a `requires` condition can read only the parameters of `save` and `const`s: `limit` is neither"
                .to_string()
        ]
    );
}

#[test]
fn mock_arm_is_not_reached_when_the_argument_breaks_a_condition() {
    let source = format!(
        "{STORE}\ntest \"a bad key never reaches the arm\" {{\n    var reached = 0\n    var key = \"\"\n    mock Store {{\n        save(_key) => {{\n            reached += 1\n            1\n        }}\n    }} in {{\n        let _ = Store.save(key)\n    }}\n}}\n"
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

const SHAPE: &str = "interface Shape {\n    fn scale(self, factor: Float) -> Float\n        requires factor > 0.0 else \"a factor is above zero\"\n}\n\nstruct Circle {\n    radius: Float,\n}\n\nimpl Shape for Circle {\n    fn scale(self, factor: Float) -> Float {\n        self.radius * factor\n    }\n}\n\nfn grow(shape: Shape, factor: Float) -> Float {\n    shape.scale(factor)\n}\n";

fn shape_main(body: &str) -> String {
    format!("{SHAPE}\npub fn main() {{\n{body}\n}}\n")
}

#[test]
fn call_through_the_interface_with_a_constant_that_breaks_a_condition_is_an_error() {
    let source = shape_main(
        "    println(\"${grow(Circle { radius: 1.0 }, 1.0)}\")\n    let shape: Shape = Circle { radius: 1.0 }\n    println(\"${shape.scale(0.0)}\")",
    );

    assert_eq!(
        (messages(&source), helps(&source)),
        (
            vec!["`Shape.scale` requires `factor > 0.0`".to_string()],
            vec!["a factor is above zero".to_string()]
        )
    );
}

#[test]
fn call_on_the_concrete_type_with_a_constant_that_breaks_a_condition_is_an_error() {
    let source = shape_main("    println(\"${Circle { radius: 1.0 }.scale(-1.0)}\")");

    assert_eq!(
        messages(&source),
        vec!["`Shape.scale` requires `factor > 0.0`".to_string()]
    );
}

#[test]
fn call_through_the_interface_with_a_variable_fails_when_it_runs() {
    let source = shape_main(
        "    var factor = 1.0 - 1.0\n    println(\"${grow(Circle { radius: 1.0 }, factor)}\")",
    );

    assert_eq!(
        run_source(&source),
        Err("`Shape.scale` requires `factor > 0.0`: a factor is above zero".to_string())
    );
}

#[test]
fn call_on_the_concrete_type_with_a_variable_fails_when_it_runs() {
    let source = shape_main(
        "    var factor = 1.0 - 1.0\n    println(\"${Circle { radius: 1.0 }.scale(factor)}\")",
    );

    assert_eq!(
        run_source(&source),
        Err("`Shape.scale` requires `factor > 0.0`: a factor is above zero".to_string())
    );
}

#[test]
fn call_that_meets_the_conditions_runs_through_the_interface_and_the_type() {
    let source = shape_main(
        "    let shape: Shape = Circle { radius: 2.0 }\n    println(\"${shape.scale(1.5)} ${Circle { radius: 2.0 }.scale(0.5)}\")",
    );

    assert_eq!(run_source(&source), Ok("3 1".to_string()));
}

#[test]
fn impl_method_with_its_own_requires_is_an_error_at_the_declaration() {
    let source = "interface Shape {\n    fn scale(self, factor: Float) -> Float\n}\n\nstruct Circle {\n    radius: Float,\n}\n\nimpl Shape for Circle {\n    fn scale(self, factor: Float) -> Float\n        requires factor > 0.0 else \"above zero\"\n    {\n        self.radius * factor\n    }\n}\n";

    assert_eq!(
        messages(source),
        vec!["the conditions of `scale` come from interface `Shape`".to_string()]
    );
}

#[test]
fn method_of_a_plain_impl_still_has_its_own_requires() {
    let source = "struct Circle {\n    radius: Float,\n}\n\nimpl Circle {\n    fn scale(self, factor: Float) -> Float\n        requires factor > 0.0 else \"above zero\"\n    {\n        self.radius * factor\n    }\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn impl_that_names_the_parameter_differently_is_checked_with_the_interface_names() {
    let source = "interface Shape {\n    fn scale(self, factor: Float) -> Float\n        requires factor > 0.0 else \"a factor is above zero\"\n}\n\nstruct Circle {\n    radius: Float,\n}\n\nimpl Shape for Circle {\n    fn scale(self, by: Float) -> Float {\n        self.radius * by\n    }\n}\n\npub fn main() {\n    var by = 0.0\n    println(\"${Circle { radius: 1.0 }.scale(by)}\")\n}\n";

    assert_eq!(
        run_source(source),
        Err("`Shape.scale` requires `factor > 0.0`: a factor is above zero".to_string())
    );
}

#[test]
fn interface_condition_that_reads_something_but_a_parameter_is_an_error() {
    let source = "interface Shape {\n    fn scale(self, factor: Float) -> Float\n        requires limit > 0.0 else \"a limit\"\n}\n";

    assert_eq!(
        messages(source),
        vec![
            "a `requires` condition can read only the parameters of `scale` and `const`s: `limit` is neither"
                .to_string()
        ]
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

#[test]
fn contract_of_a_leaf_declares_a_condition_on_a_plain_function() {
    let project = RepositoryProject::with_leafs("text_app");

    assert_eq!(
        project.call("repeat_none"),
        Err("`repeat` requires `times > 0`: at least once".to_string())
    );
}

const MIN_STORE: &str = "const min: Int = 2\n\ncapability Store {\n    fn save(n: Int) -> Int\n        requires n > min else \"above the minimum\"\n}\n";

#[test]
fn capability_condition_on_a_const_is_folded_at_the_call() {
    let source =
        format!("{MIN_STORE}\npub fn main() !Store {{\n    println(\"${{Store.save(1)}}\")\n}}\n");

    assert_eq!(
        messages(&source),
        vec!["`Store.save` requires `n > min`".to_string()]
    );
}

#[test]
fn capability_condition_reads_the_const_even_when_the_caller_has_a_local_of_that_name() {
    let source = format!(
        "{MIN_STORE}\npub fn main() !Store {{\n    let min = 0\n    var n = 1\n    println(\"${{Store.save(n)}} ${{min}}\")\n}}\n"
    );

    assert_eq!(
        run_source(&source),
        Err("`Store.save` requires `n > min`: above the minimum".to_string())
    );
}

const MIN_SIZED: &str = "const min: Int = 2\n\ninterface Sized {\n    fn grow(self, n: Int) -> Int\n        requires n > min else \"above the minimum\"\n}\n\nstruct Box {}\n\nimpl Sized for Box {\n    fn grow(self, n: Int) -> Int {\n        n\n    }\n}\n";

#[test]
fn interface_condition_on_a_const_is_folded_at_the_call() {
    let source = format!(
        "{MIN_SIZED}\nfn main() {{\n    let b: Sized = Box {{}}\n    println(\"${{b.grow(1)}}\")\n}}\n"
    );

    assert_eq!(
        messages(&source),
        vec!["`Sized.grow` requires `n > min`".to_string()]
    );
}

#[test]
fn interface_condition_reads_the_const_even_when_the_caller_has_a_local_of_that_name() {
    let source = format!(
        "{MIN_SIZED}\nfn main() {{\n    let min = 0\n    var n = 1\n    let b: Sized = Box {{}}\n    println(\"${{b.grow(n)}} ${{min}}\")\n}}\n"
    );

    assert_eq!(
        run_source(&source),
        Err("`Sized.grow` requires `n > min`: above the minimum".to_string())
    );
}
