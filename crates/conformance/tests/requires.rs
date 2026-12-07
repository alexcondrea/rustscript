//! A function or method can declare what its arguments must satisfy:
//! `requires <condition> else "<message>"` after the signature. A call with
//! constant arguments that break a condition is an error at the call; any other
//! call is checked when it runs, before the body.

use rsc_conformance::{ProjectFixture, check_source, run_source};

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

const PAGE: &str = r#"
pub fn page(items: List<Int>, size: Int) -> Int
    requires size > 0 else "a page holds at least one item"
{
    items.len() / size
}
"#;

fn with_main(main_body: &str) -> String {
    format!("{PAGE}\npub fn main() {{\n{main_body}\n}}\n")
}

#[test]
fn literal_argument_that_breaks_a_condition_is_an_error_at_the_call() {
    let source = with_main("    println(\"${page([1, 2], 0)}\")");

    assert_eq!(
        (messages(&source), helps(&source)),
        (
            vec!["`page` requires `size > 0`".to_string()],
            vec!["a page holds at least one item".to_string()]
        )
    );
}

#[test]
fn negative_literal_argument_is_constant() {
    let source = with_main("    println(\"${page([1, 2], -3)}\")");

    assert_eq!(
        messages(&source),
        vec!["`page` requires `size > 0`".to_string()]
    );
}

#[test]
fn variable_argument_compiles_and_fails_when_the_call_runs() {
    let source = with_main("    var size = 1 - 1\n    println(\"${page([1, 2], size)}\")");

    assert_eq!(
        (messages(&source), run_source(&source)),
        (
            Vec::<String>::new(),
            Err("`page` requires `size > 0`: a page holds at least one item".to_string())
        )
    );
}

#[test]
fn literal_argument_that_passes_compiles_and_runs() {
    let source = with_main("    println(\"${page([1, 2, 3, 4], 2)}\")");

    assert_eq!(run_source(&source), Ok("2".to_string()));
}

#[test]
fn condition_reads_the_length_of_a_list_literal() {
    let source = "pub fn first(items: List<Int>) -> Int\n    requires items.len() > 0 else \"a list with an item\"\n{\n    items[0] ?? 0\n}\n\npub fn main() {\n    println(\"${first([])}\")\n}\n";

    assert_eq!(
        messages(source),
        vec!["`first` requires `items.len() > 0`".to_string()]
    );
}

#[test]
fn condition_reads_a_field_of_a_struct_literal() {
    let source = "struct Window {\n    size: Int,\n}\n\npub fn open(window: Window) -> Int\n    requires window.size > 0 else \"a window has a size\"\n{\n    window.size\n}\n\npub fn main() {\n    println(\"${open(Window { size: 0 })}\")\n}\n";

    assert_eq!(
        messages(source),
        vec!["`open` requires `window.size > 0`".to_string()]
    );
}

#[test]
fn several_requires_lines_each_report_their_own_message() {
    let source = "pub fn range(low: Int, high: Int) -> Int\n    requires low >= 0 else \"low is not negative\"\n    requires high > low else \"high is above low\"\n{\n    high - low\n}\n\npub fn main() {\n    println(\"${range(-1, -2)}\")\n}\n";

    assert_eq!(
        (messages(source), helps(source)),
        (
            vec![
                "`range` requires `low >= 0`".to_string(),
                "`range` requires `high > low`".to_string()
            ],
            vec![
                "low is not negative".to_string(),
                "high is above low".to_string()
            ]
        )
    );
}

#[test]
fn second_of_several_lines_fails_when_the_call_runs() {
    let source = "pub fn range(low: Int, high: Int) -> Int\n    requires low >= 0 else \"low is not negative\"\n    requires high > low else \"high is above low\"\n{\n    high - low\n}\n\npub fn main() {\n    var low = 5\n    println(\"${range(low, 2)}\")\n}\n";

    assert_eq!(
        run_source(source),
        Err("`range` requires `high > low`: high is above low".to_string())
    );
}

#[test]
fn condition_that_calls_a_function_is_an_error_at_the_declaration() {
    let source = "fn ok(n: Int) -> Bool {\n    n > 0\n}\n\nfn f(n: Int) -> Int\n    requires ok(n) else \"positive\"\n{\n    n\n}\n";

    assert_eq!(
        messages(source),
        vec!["a `requires` condition cannot call `ok`".to_string()]
    );
}

#[test]
fn condition_that_uses_an_effect_is_an_error_at_the_declaration() {
    let source = "capability Audit {\n    fn note(text: String) -> Bool\n}\n\nfn f(n: Int) -> Int\n    requires Audit.note(\"x\") else \"noted\"\n{\n    n\n}\n";

    assert_eq!(
        messages(source),
        vec!["a `requires` condition cannot call `Audit.note`".to_string()]
    );
}

#[test]
fn condition_that_is_not_a_bool_is_an_error_at_the_declaration() {
    let source = "fn f(n: Int) -> Int\n    requires n + 1 else \"positive\"\n{\n    n\n}\n";

    assert_eq!(
        messages(source),
        vec!["a `requires` condition is a `Bool`, found `Int`".to_string()]
    );
}

#[test]
fn condition_that_names_something_but_a_parameter_is_an_error() {
    let source =
        "fn f(n: Int) -> Int\n    requires limit > n else \"below the limit\"\n{\n    n\n}\n";

    assert_eq!(
        messages(source),
        vec![
            "a `requires` condition can read only the parameters of `f` and `const`s: `limit` is neither"
                .to_string()
        ]
    );
}

#[test]
fn condition_that_uses_a_closure_is_an_error_at_the_declaration() {
    let source = "fn f(items: List<Int>) -> Int\n    requires items.len() > (fn() { 1 })() else \"one\"\n{\n    1\n}\n";

    assert_eq!(
        messages(source),
        vec!["a `requires` condition cannot contain a closure".to_string()]
    );
}

#[test]
fn requires_without_a_message_is_an_error() {
    let source = "fn f(n: Int) -> Int\n    requires n > 0\n{\n    n\n}\n";

    assert!(!messages(source).is_empty());
}

#[test]
fn method_of_a_struct_checks_its_conditions() {
    let source = "struct Row {\n    width: Int,\n}\n\nimpl Row {\n    fn cut(self, at: Int) -> Int\n        requires at <= self.width else \"inside the row\"\n    {\n        self.width - at\n    }\n}\n\npub fn main() {\n    println(\"${Row { width: 3 }.cut(5)}\")\n}\n";

    assert_eq!(
        (messages(source), helps(source)),
        (
            vec!["`cut` requires `at <= self.width`".to_string()],
            vec!["inside the row".to_string()]
        )
    );
}

#[test]
fn method_of_a_struct_checks_its_conditions_when_it_runs() {
    let source = "struct Row {\n    width: Int,\n}\n\nimpl Row {\n    fn cut(self, at: Int) -> Int\n        requires at <= self.width else \"inside the row\"\n    {\n        self.width - at\n    }\n}\n\npub fn main() {\n    let row = Row { width: 3 }\n    var at = 2 + 3\n    println(\"${row.cut(at)}\")\n}\n";

    assert_eq!(
        run_source(source),
        Err("`cut` requires `at <= self.width`: inside the row".to_string())
    );
}

const WORDS: &str = "impl String {\n    pub fn first_words(self, count: Int) -> String\n        requires count > 0 else \"at least one word\"\n    {\n        \"${self}:${count}\"\n    }\n}\n";

fn words_project(main: &str) -> ProjectFixture {
    ProjectFixture::new(&[
        ("app/rsc.toml", APP),
        ("app/src/main.rsx", main),
        ("app/src/words/words.rsx", WORDS),
    ])
}

#[test]
fn extension_method_of_another_module_checks_a_literal_at_the_call() {
    let fixture =
        words_project("use words\n\npub fn main() {\n    println(\"a b\".first_words(0))\n}\n");

    assert_eq!(
        fixture
            .check()
            .into_iter()
            .map(|d| (d.message, d.help.unwrap_or_default()))
            .collect::<Vec<_>>(),
        vec![(
            "`first_words` requires `count > 0`".to_string(),
            "at least one word".to_string()
        )]
    );
}

#[test]
fn extension_method_of_another_module_checks_a_variable_when_it_runs() {
    let fixture = words_project(
        "use words\n\npub fn main() {\n    var count = 1 - 1\n    println(\"a b\".first_words(count))\n}\n",
    );

    assert_eq!(
        fixture.run(),
        Err("`first_words` requires `count > 0`: at least one word".to_string())
    );
}

#[test]
fn extension_method_of_another_module_runs_when_the_condition_holds() {
    let fixture =
        words_project("use words\n\npub fn main() {\n    println(\"a b\".first_words(2))\n}\n");

    assert_eq!(fixture.run(), Ok("a b:2".to_string()));
}

#[test]
fn split_with_an_empty_literal_is_an_error_at_the_call() {
    let source =
        "use std/text\n\npub fn main() {\n    println(\"${\"a b\".split(\"\").len()}\")\n}\n";

    assert_eq!(
        (messages(source), helps(source)),
        (
            vec!["`split` requires `sep != \"\"`".to_string()],
            vec!["the characters of a string are `text.chars()`".to_string()]
        )
    );
}

#[test]
fn split_with_an_empty_variable_fails_when_the_call_runs() {
    let source = "use std/text\n\npub fn main() {\n    var sep = \"\"\n    println(\"${\"a b\".split(sep).len()}\")\n}\n";

    assert_eq!(
        run_source(source),
        Err(
            "`split` requires `sep != \"\"`: the characters of a string are `text.chars()`"
                .to_string()
        )
    );
}

#[test]
fn replace_with_an_empty_literal_is_an_error_at_the_call() {
    let source = "use std/text\n\npub fn main() {\n    println(\"abc\".replace(\"\", \"-\"))\n}\n";

    assert_eq!(
        (messages(source), helps(source)),
        (
            vec!["`replace` requires `from != \"\"`".to_string()],
            vec!["to put text between the characters, write `text.chars().join(to)`".to_string()]
        )
    );
}

#[test]
fn replace_with_an_empty_variable_fails_when_the_call_runs() {
    let source = "use std/text\n\npub fn main() {\n    var from = \"\"\n    println(\"abc\".replace(from, \"-\"))\n}\n";

    assert_eq!(
        run_source(source),
        Err(
            "`replace` requires `from != \"\"`: to put text between the characters, write `text.chars().join(to)`"
                .to_string()
        )
    );
}

#[test]
fn split_with_a_separator_still_runs() {
    let source = "use std/text\n\npub fn main() {\n    let sep = \" \"\n    println(\"${\"a b\".split(sep).len()}\")\n}\n";

    assert_eq!(run_source(source), Ok("2".to_string()));
}

#[test]
fn formatter_writes_each_requires_line_under_the_signature_and_round_trips() {
    let source = "pub fn range(low:Int,high:Int)->Int !Log requires low>=0 else \"low is not negative\" requires (high>low) && true else \"high is above low\" { high-low }\n";
    let formatted = rsc_fmt::format_source(source).expect("the formatter reads the source");

    assert_eq!(
        formatted,
        "pub fn range(low: Int, high: Int) -> Int !Log\n    requires low >= 0 else \"low is not negative\"\n    requires high > low && true else \"high is above low\"\n{\n    high - low\n}\n"
    );
}

#[test]
fn formatter_output_is_stable() {
    let formatted = "impl String {\n    pub fn split(self, sep: String) -> List<String>\n        requires sep != \"\" else \"the characters of a string are `text.chars()`\"\n}\n";

    assert_eq!(
        rsc_fmt::format_source(formatted).expect("the formatter reads the source"),
        formatted
    );
}

// --- a `let` whose value is a constant is a constant at the call ---

const DIVIDE: &str = "pub fn divide(n: Int, d: Int) -> Int\n    requires d != 0 else \"cannot divide by zero\"\n{\n    n / d\n}\n\n";

fn with_divide(main_body: &str) -> String {
    format!("{DIVIDE}pub fn main() {{\n{main_body}\n}}\n")
}

#[test]
fn let_with_a_literal_is_a_constant_at_the_call() {
    let source = with_divide("    let n = 0\n    println(\"${divide(10, n)}\")");

    assert_eq!(
        (messages(&source), helps(&source)),
        (
            vec!["`divide` requires `d != 0`".to_string()],
            vec!["cannot divide by zero".to_string()]
        )
    );
}

#[test]
fn let_with_an_operator_on_constants_is_a_constant() {
    let source = with_divide("    let n = 2 * 3 - 6\n    println(\"${divide(10, n)}\")");

    assert_eq!(
        messages(&source),
        vec!["`divide` requires `d != 0`".to_string()]
    );
}

#[test]
fn let_that_reads_another_constant_let_is_a_constant() {
    let source =
        with_divide("    let zero = 0\n    let n = zero + 0\n    println(\"${divide(10, n)}\")");

    assert_eq!(
        messages(&source),
        vec!["`divide` requires `d != 0`".to_string()]
    );
}

#[test]
fn let_in_an_outer_block_is_a_constant_in_an_inner_one() {
    let source = with_divide(
        "    let n = 0\n    for i in 0..2 {\n        println(\"${divide(i, n)}\")\n    }",
    );

    assert_eq!(
        messages(&source),
        vec!["`divide` requires `d != 0`".to_string()]
    );
}

#[test]
fn let_that_passes_the_condition_compiles_and_runs() {
    let source = with_divide("    let n = 2\n    println(\"${divide(10, n)}\")");

    assert_eq!(run_source(&source), Ok("5".to_string()));
}

#[test]
fn var_is_never_a_constant_and_fails_when_the_call_runs() {
    let source = with_divide("    var n = 0\n    println(\"${divide(10, n)}\")");

    assert_eq!(
        (messages(&source), run_source(&source)),
        (
            Vec::<String>::new(),
            Err("`divide` requires `d != 0`: cannot divide by zero".to_string())
        )
    );
}

#[test]
fn let_with_a_value_known_only_at_run_time_fails_when_the_call_runs() {
    let source =
        with_divide("    var count = 0\n    let n = count\n    println(\"${divide(10, n)}\")");

    assert_eq!(
        (messages(&source), run_source(&source)),
        (
            Vec::<String>::new(),
            Err("`divide` requires `d != 0`: cannot divide by zero".to_string())
        )
    );
}

#[test]
fn let_that_is_shadowed_by_a_var_is_not_a_constant() {
    let source = with_divide("    let n = 0\n    var n = 3\n    println(\"${divide(10, n)}\")");

    assert_eq!(run_source(&source), Ok("3".to_string()));
}

#[test]
fn let_that_is_shadowed_inside_a_block_is_not_a_constant_there() {
    let source = with_divide(
        "    let n = 0\n    for n in [1, 2] {\n        println(\"${divide(10, n)}\")\n    }",
    );

    assert_eq!(run_source(&source), Ok("10\n5".to_string()));
}

#[test]
fn closure_parameter_that_hides_a_constant_let_is_not_a_constant() {
    let source = with_divide(
        "    let n = 0\n    let ratio = fn(n: Int) -> Int { divide(10, n) }\n    println(\"${ratio(5)}\")",
    );

    assert_eq!(run_source(&source), Ok("2".to_string()));
}

const ABOVE_MIN: &str = "const MIN: Int = 2\n\nfn above(n: Int) -> Int\n    requires n > MIN else \"above the minimum\"\n{\n    n\n}\n";

#[test]
fn condition_that_reads_a_const_is_fine() {
    let source = format!("{ABOVE_MIN}\nfn main() {{\n    println(\"${{above(3)}}\")\n}}\n");

    assert_eq!(
        run_source(&source).map(|out| out.trim().to_string()),
        Ok("3".to_string())
    );
}

#[test]
fn call_that_breaks_a_condition_on_a_const_is_an_error_at_the_call() {
    let source = format!("{ABOVE_MIN}\nfn main() {{\n    println(\"${{above(1)}}\")\n}}\n");

    assert_eq!(
        messages(&source),
        vec!["`above` requires `n > MIN`".to_string()]
    );
}

#[test]
fn call_that_breaks_a_condition_on_a_const_stops_when_it_runs() {
    let source = format!(
        "{ABOVE_MIN}\nfn main() {{\n    var n = 1\n    n = n + 0\n    println(\"${{above(n)}}\")\n}}\n"
    );

    assert!(
        run_source(&source)
            .unwrap_err()
            .contains("`above` requires `n > MIN`: above the minimum")
    );
}

#[test]
fn default_that_breaks_a_condition_on_a_const_is_an_error_at_the_default() {
    let source = "const MIN: Int = 2\n\nfn above(n: Int = 1) -> Int\n    requires n > MIN else \"above the minimum\"\n{\n    n\n}\n";

    assert_eq!(
        messages(source),
        vec!["the default of `n` breaks `n > MIN`".to_string()]
    );
}

#[test]
fn condition_on_a_const_of_another_module_is_fine() {
    let limits = "const MIN: Int = 2\n\npub fn above(n: Int) -> Int\n    requires n > MIN else \"above the minimum\"\n{\n    n\n}\n";
    let main = "use limits\n\nfn main() {\n    println(\"${limits::above(3)}\")\n}\n";
    let project = ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/limits/limits.rsx", limits),
    ]);

    assert_eq!(project.run().unwrap_or_else(|e| e), "3");
}

#[test]
fn call_from_another_module_that_breaks_a_condition_on_a_const_is_an_error() {
    let limits = "const MIN: Int = 2\n\npub fn above(n: Int) -> Int\n    requires n > MIN else \"above the minimum\"\n{\n    n\n}\n";
    let main = "use limits\n\nfn main() {\n    println(\"${limits::above(1)}\")\n}\n";
    let project = ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/limits/limits.rsx", limits),
    ]);

    assert_eq!(
        project
            .check()
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>(),
        vec!["`above` requires `n > MIN`".to_string()]
    );
}
