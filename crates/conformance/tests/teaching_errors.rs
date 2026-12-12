//! Each wrong habit gets one error whose help names what to write instead,
//! with no error behind it that is only a consequence.

use rsc_conformance::check_source;

fn one_error(source: &str) -> (String, String) {
    let mut errors = check_source(source);
    assert_eq!(
        errors.len(),
        1,
        "{:#?}",
        errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>()
    );
    let error = errors.remove(0);
    (error.message, error.help.unwrap_or_default())
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

fn in_main(body: &str) -> String {
    format!("fn main() {{\n{body}\n}}\n")
}

#[test]
fn test_calling_a_capability_is_told_to_mock_it() {
    let source = "capability Store {\n    fn get() -> Int\n}\n\ntest \"x\" {\n    let n = Store.get()\n    assert(n == 1)\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "a test cannot declare `!Store`, so it cannot call `Store` as it is",
            "tests have no effects in their signature: wrap the call in `mock Store { ... } in { ... }`"
        )
    );
}

#[test]
fn default_calling_a_capability_is_told_it_cannot() {
    let source = "capability Store {\n    fn get() -> Int\n}\n\nstruct P {\n    n: Int = Store.get(),\n}\n\nfn main() {\n    let p = P {}\n    println(\"${p.n}\")\n}\n";
    let (message, help) = one_error(source);

    assert_eq!(
        (
            message.as_str(),
            help.starts_with("a default value is computed without effects")
        ),
        ("a default value cannot use capability `Store`", true)
    );
}

#[test]
fn method_of_the_root_module_and_a_standard_module_names_both() {
    let source = "use std/list\n\nimpl List<Int> {\n    pub fn contains(self, x: Int) -> Bool {\n        true\n    }\n}\n\nfn main() {\n    println(\"${[1].contains(1)}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`contains` of `List` comes from both `std/list` and the root module",
            "rename `contains` in the root module, or remove the line `use std/list`"
        )
    );
}

#[test]
fn optional_of_an_optional_is_one_error() {
    let source = "fn f(x: (Int?)?) -> Int {\n    1\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "an optional of an optional is not allowed",
            "to tell more than \"a value or nothing\" apart, use a `Result<Int, String>`, or an enum with a variant for each case: `enum Lookup { Found(Int), Missing, Unset }`"
        )
    );
}

#[test]
fn enum_of_the_nested_optional_help_checks() {
    check_clean("enum Lookup { Found(Int), Missing, Unset }\n");
}

fn check_clean(source: &str) {
    assert_eq!(check_source(source).len(), 0);
}

#[test]
fn assigning_to_a_parameter_is_told_to_copy_it() {
    let source = "fn f(n: Int) -> Int {\n    n = n + 1\n    n\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "cannot mutate immutable binding `n`",
            "a parameter cannot be changed: copy it into a `var` with `var n2 = n` and change that"
        )
    );
}

#[test]
fn guard_help_names_the_matched_value() {
    let source = "fn f(n: Int) -> Int {\n    match n {\n        x if x > 1 => x,\n        _ => 0,\n    }\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "a guard on a pattern that matches everything is an `if`",
            "write `if n > 1 { n } else { ... }`"
        )
    );
}

#[test]
fn type_path_call_of_a_self_method_is_told_to_call_it_on_a_value() {
    let source = "struct P {\n    n: Int,\n}\n\nimpl P {\n    fn get(self) -> Int {\n        self.n\n    }\n}\n\nfn main() {\n    let x = P { n: 1 }\n    println(\"${P::get(x)}\")\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`P::get` is not an enum variant",
            "call it on a value: `x.get()`"
        )
    );
}

#[test]
fn struct_pattern_on_an_interface_value_is_one_error() {
    let source = "interface Shape {\n    fn area(self) -> Int\n}\n\nstruct Sq {\n    s: Int,\n}\n\nimpl Shape for Sq {\n    fn area(self) -> Int {\n        self.s\n    }\n}\n\nfn f(a: Shape) -> Int {\n    match a {\n        Sq { s } => s,\n    }\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "an interface value is matched by calling its methods",
            "ask `Shape` through its methods, as in `a.area()`"
        )
    );
}

#[test]
fn null_and_undefined_name_none() {
    let help = "RustScript has no null: use `None` with a `T?` type";

    assert_eq!(
        [
            one_error(&in_main("    let x = null")),
            one_error(&in_main("    let x = undefined")),
        ],
        [
            pair("unknown identifier `null`", help),
            pair("unknown identifier `undefined`", help)
        ]
    );
}

#[test]
fn if_on_an_int_is_told_to_compare() {
    let source = in_main("    let x = 1\n    if x {\n        println(\"a\")\n    }");

    assert_eq!(
        one_error(&source),
        pair("an `if` needs a `Bool`", "write `if x != 0`")
    );
}

#[test]
fn triple_equals_is_one_error() {
    let source = in_main("    let x = 1\n    println(\"${x === 5}\")");

    assert_eq!(
        one_error(&source),
        pair("`===` is not used in RustScript", "write `x == 5`")
    );
}

#[test]
fn triple_not_equals_is_one_error() {
    let source = in_main("    let x = 1\n    println(\"${x !== 5}\")");

    assert_eq!(
        one_error(&source),
        pair("`!==` is not used in RustScript", "write `x != 5`")
    );
}

#[test]
fn length_is_told_to_be_len() {
    let source = in_main("    let xs = [1]\n    println(\"${xs.length}\")");

    assert_eq!(
        one_error(&source),
        pair("type `List<Int>` has no field `length`", "write `xs.len()`")
    );
}

#[test]
fn numbered_field_of_a_tuple_is_told_to_take_it_apart() {
    let source = in_main("    let t = (1, 2)\n    println(\"${t.0}\")");

    assert_eq!(
        one_error(&source),
        pair(
            "a tuple has no numbered fields",
            "take a tuple apart with `let (a, b) = t`"
        )
    );
}

#[test]
fn exponent_is_told_to_write_the_number_out() {
    let source = in_main("    let x = 1.5e3\n    println(\"${x}\")");

    assert_eq!(
        one_error(&source),
        pair(
            "a number is not written with an exponent: `1.5e3`",
            "write the number out: `1500.0`"
        )
    );
}

#[test]
fn arrow_closure_is_one_error() {
    let source = in_main("    let f = (x) => x + 1\n    println(\"${f(1)}\")");

    assert_eq!(
        one_error(&source),
        pair(
            "`(x) => body` is not a closure in RustScript",
            "a closure is written `fn(x) { x + 1 }`"
        )
    );
}

#[test]
fn ternary_is_one_error() {
    let source = in_main("    let a = true\n    let y = a ? 1 : 2\n    println(\"${y}\")");

    assert_eq!(
        one_error(&source),
        pair(
            "`a ? b : c` is not used in RustScript",
            "write `if a { 1 } else { 2 }`"
        )
    );
}

#[test]
fn while_is_one_error() {
    let source = in_main("    var i = 0\n    while i < 3 {\n        i += 1\n    }");

    assert_eq!(one_error(&source).0, "`while` is not used in RustScript");
}

#[test]
fn loop_is_one_error() {
    let source = in_main("    loop {\n        break\n    }");

    assert_eq!(one_error(&source).0, "`loop` is not used in RustScript");
}

#[test]
fn rest_before_the_last_element_is_one_error() {
    let source = "fn f(xs: List<Int>) -> Int {\n    match xs {\n        [.., last] => last,\n        _ => 0,\n    }\n}\n";

    assert_eq!(one_error(source).0, "the rest of a list pattern comes last");
}

#[test]
fn bound_on_a_type_parameter_is_one_error() {
    let source = "interface Named {\n    fn name(self) -> String\n}\n\nfn f<T: Named>(x: T) -> String {\n    x.name()\n}\n";

    assert_eq!(
        one_error(source),
        (
            "a generic takes only `Equatable` or `Ordered` as a bound".to_string(),
            "take the interface as the parameter type: `fn f(x: Named)`".to_string()
        )
    );
}

#[test]
fn map_on_a_base_list_is_told_to_use_for() {
    let source = in_main(
        "    let xs = [1, 2]\n    let ys = xs.map(fn(x) { x + 1 })\n    println(\"${ys.len()}\")",
    );

    assert_eq!(
        one_error(&source),
        pair(
            "type `List<Int>` has no method `map`",
            "write `for x in xs { ... }`"
        )
    );
}

#[test]
fn filter_on_a_base_list_is_told_to_use_for() {
    let source = in_main(
        "    let xs = [1, 2]\n    let ys = xs.filter(fn(x) { x > 1 })\n    println(\"${ys.len()}\")",
    );

    assert_eq!(one_error(&source).1, "write `for x in xs { ... }`");
}

#[test]
fn comparing_an_int_with_none_never_prints_an_inference_variable() {
    let source = in_main("    let a = 1\n    println(\"${a == None}\")");

    assert_eq!(one_error(&source).0, "`a` is an `Int`, not an optional");
}

#[test]
fn top_level_item_help_lists_every_item_kind() {
    let help = one_error("static MAX = 5\n").1;

    assert_eq!(
        help,
        "top-level files contain `use`, `struct`, `enum`, `interface`, `impl`, `capability`, `fn`, `const`, or `test`"
    );
}

#[test]
fn unknown_escape_help_agrees_with_the_dollar_error() {
    let source = in_main("    println(\"a\\qb\")");

    assert_eq!(
        one_error(&source).1,
        "valid escapes are `\\n`, `\\r`, `\\t`, `\\\"`, `\\\\`, `\\u{e9}` and `\\${` for a literal `${`"
    );
}

#[test]
fn decimal_literal_help_does_not_repeat_the_message() {
    let source =
        in_main("    let d = 9999999999999999999999999999999999999999999d\n    println(\"${d}\")");
    let (message, help) = one_error(&source);

    assert_eq!(
        (message.contains(':'), help.contains("does not fit")),
        (false, false)
    );
}
