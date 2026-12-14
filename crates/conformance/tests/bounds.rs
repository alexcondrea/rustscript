//! `Equatable` and `Ordered` as the bounds of a type parameter: what the
//! body may do with a `T`, and what a call has to give it.

use rsc_conformance::{check_source, run_source};

fn errors(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|e| (e.message, e.help.unwrap_or_default()))
        .collect()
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

const MAX: &str = "fn max<T: Ordered>(a: T, b: T) -> T {\n    if a > b { a } else { b }\n}\n";
const POINT: &str = "struct Point {\n    x: Int,\n    y: Int,\n}\n";

#[test]
fn an_ordered_parameter_is_compared_with_less_than() {
    assert_eq!(
        printed(MAX, "println(\"${max(3, 8)} ${max(\"b\", \"a\")}\")"),
        "8 b"
    );
}

#[test]
fn ordered_accepts_every_type_that_less_than_accepts() {
    let body = "let a = max(1.5, 0.5)\nlet b = max(2d, 1d)\nlet c = max(DateTime.from_unix(5), DateTime.from_unix(9))\nprintln(\"${a} ${b} ${c.unix()}\")";
    assert_eq!(printed(MAX, body), "1.5 2 9");
}

#[test]
fn an_equatable_parameter_is_compared_with_equals() {
    let items = "fn has<T: Equatable>(items: List<T>, x: T) -> Bool {\n    for item in items {\n        if item == x {\n            return true\n        }\n    }\n    false\n}\n";
    assert_eq!(
        printed(
            items,
            "println(\"${has([1, 2], 2)} ${has([\"a\"], \"b\")}\")"
        ),
        "true false"
    );
}

#[test]
fn ordered_includes_equatable() {
    let source = "fn same<T: Ordered>(a: T, b: T) -> Bool {\n    a == b\n}\nfn main() {\n    println(\"${same(1, 1)}\")\n}\n";
    assert_eq!(errors(source), []);
}

#[test]
fn a_bound_is_written_on_an_impl_and_on_a_method() {
    let items = "struct Box<T> {\n    v: T,\n}\n\nimpl<T: Ordered> Box {\n    fn bigger(self, other: T) -> Bool {\n        self.v > other\n    }\n}\n\nimpl<T> Box {\n    fn lower<U: Ordered>(self, a: U, b: U) -> Bool {\n        a < b\n    }\n}\n";
    let body = "let b = Box { v: 5 }\nprintln(\"${b.bigger(3)} ${b.lower(1, 2)}\")";
    assert_eq!(printed(items, body), "true true");
}

#[test]
fn an_interface_is_not_a_bound() {
    let source = "interface Named {\n    fn name(self) -> String\n}\n\nfn f<T: Named>(x: T) -> String {\n    x.name()\n}\n";
    assert_eq!(
        errors(source),
        vec![pair(
            "a generic takes only `Equatable` or `Ordered` as a bound",
            "take the interface as the parameter type: `fn f(x: Named)`"
        )]
    );
}

#[test]
fn the_help_of_an_interface_bound_compiles() {
    let source = "interface Named {\n    fn name(self) -> String\n}\n\nfn f(x: Named) -> String {\n    x.name()\n}\n";
    assert_eq!(errors(source), []);
}

#[test]
fn a_struct_takes_no_bound() {
    let source = "struct Box<T: Ordered> {\n    v: T,\n}\n";
    assert_eq!(errors(source)[0].0, "a generic type takes no bound");
}

#[test]
fn equals_on_an_unbounded_parameter_is_an_error() {
    let source = "fn eq<T>(a: T, b: T) -> Bool {\n    a == b\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`T` may not be comparable", "write `<T: Equatable>`")]
    );
}

#[test]
fn not_equals_on_a_list_of_an_unbounded_parameter_is_an_error() {
    let source = "fn differ<T>(a: List<T>, b: List<T>) -> Bool {\n    a != b\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`T` may not be comparable", "write `<T: Equatable>`")]
    );
}

#[test]
fn less_than_on_an_unbounded_parameter_is_an_error() {
    let source = "fn first<T>(a: T, b: T) -> Bool {\n    a < b\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`T` may not be ordered", "write `<T: Ordered>`")]
    );
}

#[test]
fn less_than_on_an_equatable_parameter_is_an_error() {
    let source = "fn first<T: Equatable>(a: T, b: T) -> Bool {\n    a >= b\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`T` may not be ordered", "write `<T: Ordered>`")]
    );
}

#[test]
fn contains_on_a_list_of_an_unbounded_parameter_is_an_error() {
    let source =
        "use std/list\n\nfn has<T>(items: List<T>, x: T) -> Bool {\n    items.contains(x)\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`T` may not be comparable", "write `<T: Equatable>`")]
    );
}

#[test]
fn contains_on_a_list_of_an_equatable_parameter_is_fine() {
    let source = "use std/list\n\nfn has<T: Equatable>(items: List<T>, x: T) -> Bool {\n    items.contains(x)\n}\n";
    assert_eq!(errors(source), []);
}

#[test]
fn sort_by_key_on_an_unbounded_key_is_an_error() {
    let source = "use std/list\n\nfn order<T, K>(items: List<T>, key: fn(T) -> K) -> List<T> {\n    items.sort_by_key(key)\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`K` may not be ordered", "write `<K: Ordered>`")]
    );
}

#[test]
fn a_generic_call_with_an_unbounded_parameter_is_an_error() {
    let source = format!("{MAX}\nfn wrap<T>(a: T, b: T) -> T {{\n    max(a, b)\n}}\n");
    assert_eq!(
        errors(&source),
        vec![pair("`T` may not be ordered", "write `<T: Ordered>`")]
    );
}

#[test]
fn a_generic_call_with_a_bounded_parameter_is_fine() {
    let source = format!("{MAX}\nfn wrap<T: Ordered>(a: T, b: T) -> T {{\n    max(a, b)\n}}\n");
    assert_eq!(errors(&source), []);
}

#[test]
fn a_function_cannot_be_an_equatable_argument() {
    let source = "fn eq<T: Equatable>(a: T, b: T) -> Bool {\n    a == b\n}\n\nfn double(n: Int) -> Int {\n    n * 2\n}\n\nfn main() {\n    println(\"${eq(double, double)}\")\n}\n";
    assert_eq!(
        errors(source),
        vec![pair(
            "`eq` needs `T: Equatable`, and `fn(Int) -> Int` cannot be compared",
            "compare the values the functions return"
        )]
    );
}

#[test]
fn an_unbounded_equals_needs_equatable_and_the_call_is_rejected_with_it() {
    let source = "fn eq<T>(a: T, b: T) -> Bool {\n    a == b\n}\n\nfn double(n: Int) -> Int {\n    n * 2\n}\n\nfn main() {\n    println(\"${eq(double, double)}\")\n}\n";
    assert_eq!(errors(source).len(), 1);
}

#[test]
fn a_struct_cannot_be_an_ordered_argument() {
    let source = format!(
        "{MAX}\n{POINT}\nfn main() {{\n    let a = Point {{ x: 1, y: 2 }}\n    let b = Point {{ x: 2, y: 1 }}\n    println(\"${{max(a, b).x}}\")\n}}\n"
    );
    assert_eq!(
        errors(&source),
        vec![pair(
            "`max` needs `T: Ordered`, and `Point` cannot be ordered",
            "compare a field instead, e.g. `max(a.x, b.x)`"
        )]
    );
}

#[test]
fn a_list_cannot_be_an_ordered_argument() {
    let source = format!("{MAX}\nfn main() {{\n    println(\"${{max([1], [2])}}\")\n}}\n");
    assert_eq!(
        errors(&source)[0].0,
        "`max` needs `T: Ordered`, and `List<Int>` cannot be ordered"
    );
}

#[test]
fn a_bool_cannot_be_an_ordered_argument() {
    let source = format!("{MAX}\nfn main() {{\n    println(\"${{max(true, false)}}\")\n}}\n");
    assert_eq!(
        errors(&source)[0].0,
        "`max` needs `T: Ordered`, and `Bool` cannot be ordered"
    );
}

#[test]
fn sort_by_key_with_a_function_as_the_key_is_an_error() {
    let source = "use std/list\n\nfn main() {\n    let items = [1, 2]\n    let sorted = items.sort_by_key(fn(n) { fn() { n } })\n    println(\"${sorted.len()}\")\n}\n";
    assert_eq!(
        errors(source),
        vec![pair(
            "`sort_by_key` needs `K: Ordered`, and `fn() -> Int` cannot be ordered",
            "use a key that can be ordered: an `Int`, `Float`, `Decimal`, `BigInt`, `String`, `DateTime`, `Date` or `Duration`, such as a field"
        )]
    );
}

#[test]
fn sort_by_key_with_a_struct_as_the_key_is_an_error() {
    let source = format!(
        "use std/list\n\n{POINT}\nfn main() {{\n    let items = [1, 2]\n    let sorted = items.sort_by_key(fn(n) {{ Point {{ x: n, y: n }} }})\n    println(\"${{sorted.len()}}\")\n}}\n"
    );
    assert_eq!(
        errors(&source)[0].0,
        "`sort_by_key` needs `K: Ordered`, and `Point` cannot be ordered"
    );
}

#[test]
fn sort_by_key_with_text_numbers_and_dates_is_fine() {
    let source = "use std/list\n\nfn main() {\n    let names = [\"b\", \"a\"]\n    println(\"${names.sort_by_key(fn(n) { n })} ${[3, 1].sort_by_key(fn(n) { n })}\")\n}\n";
    assert_eq!(errors(source), []);
}

#[test]
fn contains_key_and_group_by_keep_working_on_plain_values() {
    let source = "use std/list\nuse std/map\n\nfn main() {\n    let groups = [1, 2, 3].group_by(fn(n) { n % 2 })\n    println(\"${groups.contains_key(1)}\")\n}\n";
    assert_eq!(errors(source), []);
}

#[test]
fn rsc_fmt_keeps_the_bounds() {
    let formatted = rsc_fmt::format_source(
        "fn max<T:Ordered,U>(a:T,b:T,c:U)->T{\n if a>b{a}else{b}\n}\nimpl<T:Equatable> List {\n}\n",
    )
    .expect("formatted");
    assert!(formatted.contains("fn max<T: Ordered, U>("), "{formatted}");
}

const LT: &str = "fn lt<T: Ordered>(a: T, b: T) -> Bool {\n    a < b\n}\n";

#[test]
fn an_ordered_function_passed_as_a_value_keeps_its_bound() {
    let source = format!(
        "{LT}\nfn apply(f: fn(Bool, Bool) -> Bool) -> Bool {{\n    f(true, false)\n}}\n\nfn main() {{\n    println(\"${{apply(lt)}}\")\n}}\n"
    );
    assert_eq!(
        errors(&source),
        vec![pair(
            "`lt` needs `T: Ordered`, and `Bool` cannot be ordered",
            "use `lt` where `T` is an `Int`, `Float`, `Decimal`, `BigInt`, `String`, `DateTime`, `Date` or `Duration`"
        )]
    );
}

#[test]
fn an_equatable_function_bound_to_a_name_keeps_its_bound() {
    let source = "fn eq<T: Equatable>(a: T, b: T) -> Bool {\n    a == b\n}\n\nfn double(n: Int) -> Int {\n    n * 2\n}\n\nfn main() {\n    let e = eq\n    println(\"${e(double, double)}\")\n}\n";
    assert_eq!(
        errors(source),
        vec![pair(
            "`eq` needs `T: Equatable`, and `fn(Int) -> Int` cannot be compared",
            "compare the values the functions return"
        )]
    );
}

#[test]
fn an_ordered_function_passed_as_a_value_for_an_ordered_type_is_fine() {
    let source = format!("{LT}\nfn apply(f: fn(Int, Int) -> Bool) -> Bool {{\n    f(1, 2)\n}}");
    assert_eq!(printed(&source, "    println(\"${apply(lt)}\")"), "true");
}

#[test]
fn a_generic_struct_of_an_equatable_parameter_is_compared() {
    let items = "struct Box<T> {\n    v: T,\n}\n\nfn same<U: Equatable>(a: Box<U>, b: Box<U>) -> Bool {\n    a == b\n}\n";
    assert_eq!(
        printed(
            items,
            "    println(\"${same(Box { v: 1 }, Box { v: 1 })} ${same(Box { v: 1 }, Box { v: 2 })}\")"
        ),
        "true false"
    );
}

#[test]
fn a_generic_enum_of_an_equatable_parameter_is_compared() {
    let items = "enum Slot<T> {\n    Empty,\n    Full(T),\n}\n\nfn same<U: Equatable>(a: Slot<U>, b: Slot<U>) -> Bool {\n    a == b\n}\n";
    assert_eq!(
        printed(
            items,
            "    println(\"${same(Slot::Full(1), Slot::Full(1))}\")"
        ),
        "true"
    );
}

#[test]
fn a_generic_struct_of_an_unbounded_parameter_is_still_an_error() {
    let source = "struct Box<T> {\n    v: T,\n}\n\nfn same<U>(a: Box<U>, b: Box<U>) -> Bool {\n    a == b\n}\n";
    assert_eq!(
        errors(source),
        vec![pair("`U` may not be comparable", "write `<U: Equatable>`")]
    );
}
