//! `const`: a named value known when the program is compiled, used by its
//! name in its module and as `module::NAME` from another one.

use rsc_conformance::{ProjectFixture, check_source, run_source, run_test_source};

fn one_error(source: &str) -> (String, String) {
    let errors = check_source(source);
    assert_eq!(
        errors.len(),
        1,
        "{:#?}",
        errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>()
    );
    (
        errors[0].message.clone(),
        errors[0].help.clone().unwrap_or_default(),
    )
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

fn printed(items: &str, body: &str) -> String {
    run_source(&format!("{items}\n\nfn main() {{\n{body}\n}}\n"))
        .unwrap_or_else(|error| error)
        .trim()
        .to_string()
}

const NOT_COMPILE_TIME: &str = "a `const` holds a value known when the program is compiled";

#[test]
fn a_const_is_used_by_its_name() {
    assert_eq!(
        printed("const MAX: Int = 10", "println(\"${MAX + 1}\")"),
        "11"
    );
}

#[test]
fn a_const_can_use_another_const_and_operators() {
    let items = "const MAX: Int = 10\nconst LIMIT: Int = MAX * 2 - 1";
    assert_eq!(printed(items, "println(\"${LIMIT}\")"), "19");
}

#[test]
fn a_const_can_hold_lists_maps_tuples_structs_and_enums() {
    let items = "struct P { x: Int }\nenum Shape { Dot, Circle(Float) }\nconst L: List<Int> = [1, 2]\nconst M: Map<String, Int> = {\"a\": 1}\nconst T: (Int, String) = (1, \"x\")\nconst S: P = P { x: 3 }\nconst E: Shape = Shape::Circle(1.5)";
    assert_eq!(
        printed(items, "println(\"${L} ${M} ${T} ${S.x} ${E}\")"),
        "[1, 2] {\"a\": 1} (1, \"x\") 3 Shape::Circle(1.5)"
    );
}

#[test]
fn a_const_is_a_default_value() {
    let items = "const CAP: Int = 4\nfn capped(n: Int, cap: Int = CAP) -> Int { n * cap }";
    assert_eq!(printed(items, "println(\"${capped(2)}\")"), "8");
}

#[test]
fn a_const_is_a_constant_for_requires() {
    let items = "const ZERO: Int = 0\nfn page(size: Int) -> Int requires size > 0 else \"a size is above zero\" { size }";
    assert_eq!(
        one_error(&format!(
            "{items}\nfn main() {{\n    println(\"${{page(ZERO)}}\")\n}}\n"
        )),
        pair("`page` requires `size > 0`", "a size is above zero")
    );
}

#[test]
fn a_const_default_that_breaks_requires_is_an_error() {
    let source = "const ZERO: Int = 0\nfn page(size: Int = ZERO) -> Int requires size > 0 else \"a size is above zero\" { size }\nfn main() {\n    println(\"${page()}\")\n}\n";
    assert_eq!(
        one_error(source),
        pair(
            "the default of `size` breaks `size > 0`",
            "a size is above zero"
        )
    );
}

#[test]
fn a_call_is_not_a_const() {
    let source = "fn f() -> Int { 1 }\nconst A: Int = f()\nfn main() {\n    println(\"${A}\")\n}\n";
    let (message, help) = one_error(source);
    assert_eq!(
        (
            message.as_str(),
            help.contains("`f`") || help.contains("call")
        ),
        (NOT_COMPILE_TIME, true)
    );
}

#[test]
fn a_capability_is_not_a_const() {
    let source = "use std/clock::{Clock}\nconst A: DateTime = Clock.now()\nfn main() {\n    println(\"${A}\")\n}\n";
    assert_eq!(one_error(source).0, NOT_COMPILE_TIME);
}

#[test]
fn a_cycle_names_the_consts() {
    let source = "const A: Int = B\nconst B: Int = A\nfn main() {\n    println(\"${A}\")\n}\n";
    assert_eq!(
        one_error(source).0,
        "`const`s cannot use each other in a cycle: `A` -> `B` -> `A`"
    );
}

#[test]
fn a_const_needs_its_type() {
    let source = "const MAX = 10\nfn main() {}\n";
    assert_eq!(
        one_error(source),
        pair(
            "`const MAX` needs its type",
            "write the type after the name, as in `const MAX: Int = 10`"
        )
    );
}

#[test]
fn a_const_is_not_assigned() {
    let source = "const MAX: Int = 1\nfn main() {\n    MAX = 2\n}\n";
    assert_eq!(
        one_error(source),
        pair("`MAX` is a `const`", "copy it into a `var`")
    );
}

#[test]
fn a_const_copied_into_a_var_changes() {
    let items = "const MAX: Int = 1";
    assert_eq!(
        printed(items, "var n = MAX\nn += 1\nprintln(\"${n} ${MAX}\")"),
        "2 1"
    );
}

#[test]
fn a_const_of_the_wrong_type_is_an_error() {
    let source = "const MAX: Int = \"x\"\nfn main() {\n    println(\"${MAX}\")\n}\n";
    assert_eq!(
        one_error(source).0,
        "type mismatch: expected `Int`, found `String`"
    );
}

#[test]
fn a_const_is_known_in_a_test() {
    let source = "const MAX: Int = 3\ntest \"max\" {\n    assert_eq(MAX, 3)\n}\n";
    assert!(run_test_source(source).is_ok());
}

#[test]
fn a_const_inside_a_function_is_a_top_level_item() {
    assert_eq!(
        one_error("fn main() {\n    const X: Int = 1\n}\n"),
        pair(
            "a `const` is a top-level item",
            "write it outside the function, or use `let` for a value inside it"
        )
    );
}

const LIMITS: &str =
    "pub const MAX: Int = 10\nconst HIDDEN: Int = 1\npub const NAMES: List<String> = [\"a\"]\n";

fn project(main: &str) -> ProjectFixture {
    ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/limits/limits.rsx", LIMITS),
    ])
}

#[test]
fn a_pub_const_is_used_through_its_module() {
    let main = "use limits\n\nfn main() {\n    println(\"${limits::MAX} ${limits::NAMES}\")\n}\n";
    assert_eq!(
        project(main).run().unwrap_or_else(|error| error),
        "10 [\"a\"]"
    );
}

#[test]
fn a_private_const_is_private_to_its_module() {
    let main = "use limits\n\nfn main() {\n    println(\"${limits::HIDDEN}\")\n}\n";
    let errors = project(main).check();
    assert_eq!(
        errors
            .iter()
            .map(|e| (e.message.clone(), e.help.clone().unwrap_or_default()))
            .collect::<Vec<_>>(),
        vec![pair(
            "const `HIDDEN` is private to module `limits`",
            "only `pub` consts can be used from another folder: declare it `pub const HIDDEN` in `limits`"
        )]
    );
}

#[test]
fn a_module_that_is_not_imported_is_reported_for_a_const() {
    let main = "fn main() {\n    println(\"${limits::MAX}\")\n}\n";
    let errors = project(main).check();
    assert_eq!(
        errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>(),
        vec!["module `limits` is not imported in this file".to_string()]
    );
}

#[test]
fn a_const_is_not_imported_by_name() {
    let main = "use limits::{MAX}\n\nfn main() {\n    println(\"${limits::MAX}\")\n}\n";
    let errors = project(main).check();
    assert_eq!(
        errors.first().map(|e| e.message.clone()),
        Some("`MAX` is a const: a const is not imported by name".to_string())
    );
}

#[test]
fn a_const_is_a_field_default() {
    let items = "const YEARS: Int = 3\nstruct Degree { years: Int = YEARS }";
    assert_eq!(
        printed(items, "let d = Degree {}\nprintln(\"${d.years}\")"),
        "3"
    );
}

#[test]
fn let_with_the_name_of_a_const_is_one_error() {
    let source =
        "const STEP: Int = 1\n\nfn main() {\n    let STEP = 100\n    println(\"${STEP}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`STEP` is a `const`, so `let STEP` cannot bind it",
            "pick another name, as in `let step = 100`"
        )
    );
}

#[test]
fn let_with_an_upper_case_name_is_one_error() {
    let source = "fn main() {\n    let STEP = 100\n    println(\"${STEP}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`STEP` starts with an upper-case letter, so a pattern reads it as an enum variant",
            "pick another name, as in `let step = 100`"
        )
    );
}

#[test]
fn const_that_overflows_an_int_is_an_error_at_the_const() {
    assert_eq!(
        one_error("const BIG: Int = 9223372036854775807 + 1\n\nfn main() {}\n"),
        pair(
            "the value of `BIG` overflows an `Int`",
            "write a value that fits in an `Int`, at most 9223372036854775807"
        )
    );
}

#[test]
fn const_that_overflows_through_another_const_is_one_error() {
    let source = "const BIG: Int = 9223372036854775807\nconst TWICE: Int = BIG * 2\nconst MORE: Int = TWICE + 1\n\nfn main() {}\n";

    assert_eq!(
        one_error(source),
        pair(
            "the value of `TWICE` overflows an `Int`",
            "write a value that fits in an `Int`, at most 9223372036854775807"
        )
    );
}

#[test]
fn const_that_divides_by_zero_is_an_error_at_the_const() {
    assert_eq!(
        one_error("const D: Int = 1 / 0\n\nfn main() {}\n"),
        pair(
            "the value of `D` divides by zero",
            "divide by a value other than `0`"
        )
    );
}

#[test]
fn const_remainder_by_zero_is_an_error_at_the_const() {
    assert_eq!(
        one_error("const D: Int = 5 % (2 - 2)\n\nfn main() {}\n"),
        pair(
            "the value of `D` divides by zero",
            "divide by a value other than `0`"
        )
    );
}

#[test]
fn const_decimal_division_by_zero_is_an_error_at_the_const() {
    assert_eq!(
        one_error("const D: Decimal = 1.5d / 0d\n\nfn main() {}\n"),
        pair(
            "the value of `D` divides by zero",
            "divide by a value other than `0`"
        )
    );
}

#[test]
fn const_decimal_that_overflows_is_an_error_at_the_const() {
    let digits = "9".repeat(37);
    let source =
        format!("const D: Decimal = {digits}d * {digits}d * {digits}d\n\nfn main() {{}}\n");

    assert_eq!(
        one_error(&source),
        pair(
            "the value of `D` overflows a `Decimal`",
            "write a value with fewer digits"
        )
    );
}

#[test]
fn const_arithmetic_that_fits_is_fine() {
    assert_eq!(
        printed(
            "const A: Int = 9223372036854775807 - 1 + 1\nconst B: Decimal = 1.5d / 2d",
            "println(\"${A} ${B}\")"
        ),
        "9223372036854775807 0.75"
    );
}

#[test]
fn parameter_with_the_name_of_a_const_is_one_error() {
    let source = "const N: Int = 5\n\nfn f(N: Int) -> Int {\n    N\n}\n\nfn main() {\n    println(\"${f(1)}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`N` is a `const`, so the parameter `N` cannot bind it",
            "pick another name, as in `n: Int`"
        )
    );
}

#[test]
fn method_parameter_with_the_name_of_a_const_is_one_error() {
    let source = "const N: Int = 5\n\nstruct S {}\n\nimpl S {\n    fn f(self, N: Int) -> Int {\n        N\n    }\n}\n\nfn main() {\n    println(\"${S {}.f(1)}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`N` is a `const`, so the parameter `N` cannot bind it",
            "pick another name, as in `n: Int`"
        )
    );
}

#[test]
fn closure_parameter_with_the_name_of_a_const_is_one_error() {
    let source = "const Y: Int = 5\n\nfn main() {\n    let f = fn(Y: Int) -> Int { Y }\n    println(\"${f(1)}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`Y` is a `const`, so the parameter `Y` cannot bind it",
            "pick another name, as in `y: Int`"
        )
    );
}

#[test]
fn for_with_an_upper_case_name_is_one_error() {
    let source = "fn main() {\n    let xs = [1, 2]\n    for X in xs {\n        println(\"${X}\")\n    }\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`X` starts with an upper-case letter, so a pattern reads it as an enum variant",
            "pick another name, as in `x`"
        )
    );
}

#[test]
fn let_tuple_with_an_upper_case_name_is_one_error() {
    let source = "fn main() {\n    let (A, b) = (1, 2)\n    println(\"${A} ${b}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`A` starts with an upper-case letter, so a pattern reads it as an enum variant",
            "pick another name, as in `a`"
        )
    );
}

#[test]
fn parameter_with_the_name_of_a_const_in_a_folder_module_is_one_error() {
    let limits = "const N: Int = 5\n\npub fn f(N: Int) -> Int {\n    N\n}\n";
    let main = "use limits\n\nfn main() {\n    println(\"${limits::f(1)}\")\n}\n";
    let errors = ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/limits/limits.rsx", limits),
    ])
    .check();

    assert_eq!(
        errors
            .iter()
            .map(|e| (e.message.clone(), e.help.clone().unwrap_or_default()))
            .collect::<Vec<_>>(),
        vec![pair(
            "`N` is a `const`, so the parameter `N` cannot bind it",
            "pick another name, as in `n: Int`"
        )]
    );
}

#[test]
fn lower_case_parameter_may_shadow_a_lower_case_const_like_a_let() {
    let source = "const step: Int = 2\n\nfn f(step: Int) -> Int {\n    step\n}\n\nfn main() {\n    println(\"${f(1)}\")\n}\n";

    assert_eq!(
        run_source(source).map(|out| out.trim().to_string()),
        Ok("1".to_string())
    );
}
