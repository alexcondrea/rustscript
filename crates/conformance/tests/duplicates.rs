//! A name is defined once in a namespace: a second function or type with the
//! name of an earlier one is an error that points at both.

use rsc_conformance::check_source;
use rsc_diagnostics::Diagnostic;

fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

fn line_of(source: &str, offset: u32) -> usize {
    source[..offset as usize].matches('\n').count() + 1
}

const TWO_FUNCTIONS: &str = r#"fn total() -> Int {
    10
}

fn total() -> Int {
    20
}

fn main() {
    println("${total()}")
}
"#;

#[test]
fn second_function_with_the_name_of_another_is_one_error() {
    let diagnostics = check_source(TWO_FUNCTIONS);

    assert_eq!(
        messages(&diagnostics),
        ["function `total` is defined twice"]
    );
}

#[test]
fn duplicate_function_error_sits_on_the_second_and_points_at_the_first() {
    let diagnostic = check_source(TWO_FUNCTIONS).remove(0);
    let related = diagnostic.related.expect("the first definition");

    assert_eq!(
        (
            line_of(TWO_FUNCTIONS, diagnostic.span.start),
            related.label.as_str(),
            line_of(TWO_FUNCTIONS, related.span.start),
        ),
        (5, "first defined", 1)
    );
}

#[test]
fn second_struct_with_the_name_of_another_is_an_error() {
    let source = r#"struct Invoice {
    id: Int,
}

struct Invoice {
    number: String,
}
"#;

    assert_eq!(
        messages(&check_source(source)),
        ["type `Invoice` is defined twice"]
    );
}

#[test]
fn struct_and_enum_share_one_namespace() {
    let source = r#"struct Shape {
    sides: Int,
}

enum Shape {
    Circle,
    Square,
}
"#;

    assert_eq!(
        messages(&check_source(source)),
        ["type `Shape` is defined twice"]
    );
}

#[test]
fn second_interface_with_the_name_of_another_is_an_error() {
    let source = r#"interface Named {
    fn name(self) -> String
}

interface Named {
    fn label(self) -> String
}
"#;

    assert_eq!(
        messages(&check_source(source)),
        ["interface `Named` is defined twice"]
    );
}

#[test]
fn function_and_type_may_share_a_name() {
    let source = r#"struct badge {
    label: String,
}

fn badge() -> String {
    "ok"
}
"#;

    assert_eq!(messages(&check_source(source)), Vec::<&str>::new());
}

#[test]
fn type_with_the_name_of_a_standard_type_is_an_error() {
    let source = r#"use std/http::{Http}

struct Response {
    code: Int,
}
"#;

    assert_eq!(
        messages(&check_source(source)),
        ["type `Response` is defined twice"]
    );
}

#[test]
fn own_error_type_next_to_a_standard_module_is_fine() {
    let source = r#"use std/sql::{Sql}

struct Error {
    message: String,
}

fn count() -> Result<Int, Error> !Sql {
    let found = Sql.query_optional<Int>("SELECT 1", [])?
    Ok(found ?? 0)
}
"#;

    assert_eq!(messages(&check_source(source)), Vec::<&str>::new());
}

mod in_a_project {
    use rsc_conformance::ProjectFixture;

    const MAIN: &str = "fn main() {\n    println(\"${total()}\")\n}\n";
    const TOTAL_TEN: &str = "fn total() -> Int {\n    10\n}\n";
    const TOTAL_TWENTY: &str = "fn total() -> Int {\n    20\n}\n";

    #[test]
    fn same_function_in_two_files_of_one_folder_is_an_error() {
        let project = ProjectFixture::new(&[
            ("app/src/main.rsx", MAIN),
            ("app/src/invoice.rsx", TOTAL_TEN),
            ("app/src/parcel.rsx", TOTAL_TWENTY),
        ]);

        let messages: Vec<String> = project
            .check()
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect();

        assert_eq!(messages, ["function `total` is defined twice"]);
    }

    #[test]
    fn duplicate_across_files_names_both_files() {
        let project = ProjectFixture::new(&[
            ("app/src/main.rsx", MAIN),
            ("app/src/invoice.rsx", TOTAL_TEN),
            ("app/src/parcel.rsx", TOTAL_TWENTY),
        ]);

        let rendered = project.rendered();

        assert!(
            rendered.contains("--> app/src/parcel.rsx:1:1")
                && rendered.contains("= note: first defined at app/src/invoice.rsx:1:1"),
            "{rendered}"
        );
    }
}

fn errors_with_help(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

const SHOW_TWICE: &str = r#"interface Show {
    fn show(self) -> String
}

struct A {
    n: Int,
}

impl Show for A {
    fn show(self) -> String {
        "interface"
    }
}

impl A {
    fn show(self) -> String {
        "inherent"
    }
}

fn main() {
    println(A { n: 1 }.show())
}
"#;

#[test]
fn inherent_method_with_the_name_of_an_interface_method_is_an_error() {
    assert_eq!(
        errors_with_help(SHOW_TWICE),
        [(
            "`A` has two methods named `show`".to_string(),
            "rename the method in `impl A`".to_string()
        )]
    );
}

#[test]
fn error_for_two_methods_sits_on_the_second() {
    let diagnostic = check_source(SHOW_TWICE).remove(0);

    assert_eq!(line_of(SHOW_TWICE, diagnostic.span.start), 16);
}

#[test]
fn second_impl_of_an_interface_for_a_type_is_an_error() {
    let source = r#"interface Show {
    fn show(self) -> String
}

struct A {
    n: Int,
}

impl Show for A {
    fn show(self) -> String {
        "one"
    }
}

impl Show for A {
    fn show(self) -> String {
        "two"
    }
}

fn main() {
    println(A { n: 1 }.show())
}
"#;

    assert_eq!(
        messages(&check_source(source)),
        ["`Show` is already implemented for `A`"]
    );
}

#[test]
fn methods_with_different_names_in_two_impls_are_fine() {
    let source = r#"struct A {
    n: Int,
}

impl A {
    fn one(self) -> Int {
        1
    }
}

impl A {
    fn two(self) -> Int {
        2
    }
}

fn main() {
    println("${A { n: 1 }.one() + A { n: 1 }.two()}")
}
"#;

    assert_eq!(messages(&check_source(source)), Vec::<&str>::new());
}

#[test]
fn const_and_function_with_one_name_say_what_the_two_are() {
    let source =
        "const N: Int = 5\n\nfn N() -> Int {\n    1\n}\n\nfn main() {\n    println(\"${N}\")\n}\n";

    assert_eq!(
        messages(&check_source(source)),
        ["a `const` and a function are both named `N`"]
    );
}

#[test]
fn struct_and_interface_with_one_name_say_what_the_two_are() {
    let source =
        "struct Named {\n    n: Int,\n}\n\ninterface Named {\n    fn name(self) -> String\n}\n";

    assert_eq!(
        messages(&check_source(source)),
        ["a type and an interface are both named `Named`"]
    );
}
