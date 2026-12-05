//! Closures capture values. A change to a variable of the enclosing function
//! inside a closure would be lost silently, so it is a compile error.

use rsc_conformance::check_source;

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn in_main(body: &str) -> String {
    format!("pub struct P {{ pub n: Int }}\npub fn demo() -> Int {{\n{body}\n}}\n")
}

#[test]
fn closure_adding_to_an_outer_var_is_an_error() {
    let source = in_main("var count = 0\nlet increment = fn() { count += 1 }\nincrement()\ncount");

    assert_eq!(
        messages(&source),
        vec![
            "closure cannot change `count`, which belongs to the enclosing function; closures capture values"
        ]
    );
}

#[test]
fn closure_change_error_shows_how_to_return_the_new_value() {
    let source = in_main("var count = 0\nlet increment = fn() { count += 1 }\nincrement()\ncount");

    let help = check_source(&source).remove(0).help.unwrap_or_default();

    assert!(help.contains("count = "), "{help}");
}

#[test]
fn closure_pushing_to_an_outer_list_is_an_error() {
    let source = in_main("var xs = [1]\nlet add = fn() { xs.push(2) }\nadd()\nxs.len()");

    assert_eq!(messages(&source).len(), 1);
}

#[test]
fn closure_setting_a_field_of_an_outer_struct_is_an_error() {
    let source = in_main("var p = P { n: 1 }\nlet set = fn() { p.n = 2 }\nset()\np.n");

    assert_eq!(messages(&source).len(), 1);
}

#[test]
fn closure_inserting_into_an_outer_map_is_an_error() {
    let source =
        in_main("var m: Map<String, Int> = {}\nlet set = fn() { m[\"a\"] = 1 }\nset()\nm.len()");

    assert_eq!(messages(&source).len(), 1);
}

#[test]
fn closure_changing_self_of_a_mut_method_is_an_error() {
    let source = r#"
pub struct P { pub n: Int }
impl P {
    pub fn bump(mut self) {
        let go = fn() { self.n += 1 }
        go()
    }
}
"#;

    assert_eq!(messages(source).len(), 1);
}

#[test]
fn nested_closure_changing_a_var_of_its_outer_closure_is_an_error() {
    let source = in_main(
        "let outer = fn() -> Int {\nvar inner_count = 0\nlet inner = fn() { inner_count += 1 }\ninner()\ninner_count\n}\nouter()",
    );

    assert_eq!(messages(&source).len(), 1);
}

#[test]
fn closure_reading_an_outer_var_is_fine() {
    let source = in_main("let count = 1\nlet read = fn() -> Int { count + 1 }\nread()");

    assert_eq!(messages(&source), Vec::<String>::new());
}

#[test]
fn closure_changing_its_own_var_is_fine() {
    let source = in_main("let make = fn() -> Int {\nvar local = 1\nlocal += 1\nlocal\n}\nmake()");

    assert_eq!(messages(&source), Vec::<String>::new());
}

#[test]
fn closure_changing_a_var_shadowing_an_outer_one_is_fine() {
    let source = in_main(
        "var count = 0\nlet make = fn() -> Int {\nvar count = 5\ncount += 1\ncount\n}\ncount += 1\nmake() + count",
    );

    assert_eq!(messages(&source), Vec::<String>::new());
}

fn error_of(source: &str) -> (String, String) {
    let diagnostic = check_source(source).remove(0);
    (diagnostic.message, diagnostic.help.unwrap_or_default())
}

#[test]
fn break_inside_a_closure_in_a_loop_is_an_error() {
    let source = in_main("for i in 0..3 {\nlet g = fn() { break }\ng()\n}\n0");

    assert_eq!(
        error_of(&source),
        (
            "`break` cannot leave a closure".to_string(),
            "return a value from the closure and write `break` in the loop".to_string()
        )
    );
}

#[test]
fn continue_inside_a_closure_in_a_loop_is_an_error() {
    let source = in_main("for i in 0..3 {\nlet g = fn() { continue }\ng()\n}\n0");

    assert_eq!(
        error_of(&source),
        (
            "`continue` cannot leave a closure".to_string(),
            "return a value from the closure and write `continue` in the loop".to_string()
        )
    );
}

#[test]
fn loop_written_inside_a_closure_keeps_its_own_break() {
    let source = in_main("let g = fn() { for i in 0..3 { if i == 1 { break } } }\ng()\n0");

    assert_eq!(messages(&source), Vec::<String>::new());
}
