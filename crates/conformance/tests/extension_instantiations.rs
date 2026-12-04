//! A module can add a method to one instantiation of a built-in generic type
//! (`impl List<String> { ... }`), and the same method name can be declared for
//! several instantiations that do not overlap.

use rsc_conformance::{ProjectFixture, check_source, run_source};

const APP: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn project(main: &str, modules: &[(&str, &str)]) -> ProjectFixture {
    let mut files = vec![("app/rsc.toml", APP), ("app/src/main.rsx", main)];
    files.extend_from_slice(modules);
    ProjectFixture::new(&files)
}

const TOTALS: &str = r#"
impl List<Int> {
    fn total(self) -> Int {
        var sum = 0
        for n in self {
            sum = sum + n
        }
        sum
    }
}

impl List<String> {
    fn total(self) -> Int {
        var count = 0
        for s in self {
            count = count + s.len()
        }
        count
    }
}
"#;

#[test]
fn impl_for_one_instantiation_of_a_list_runs() {
    let source = format!(
        "{TOTALS}\npub fn main() {{\n    println(\"${{[1, 2, 3].total()}} ${{[\"ab\", \"c\"].total()}}\")\n}}\n"
    );

    assert_eq!(run_source(&source), Ok("6 3".to_string()));
}

#[test]
fn method_of_several_impls_is_not_a_method_of_other_instantiations() {
    let source = format!("{TOTALS}\npub fn main() {{\n    println(\"${{[1.5].total()}}\")\n}}\n");

    assert_eq!(
        messages(&source),
        ["`total` is a method of `List<Int>` and `List<String>`, not of `List<Float>`"]
    );
}

#[test]
fn impl_for_a_map_with_a_concrete_key_and_a_type_parameter_runs() {
    let source = r#"
impl<V> Map<String, V> {
    fn count_keys(self) -> Int {
        self.len()
    }
}

impl Map<Int, Int> {
    fn count_keys(self) -> Int {
        0 - self.len()
    }
}

pub fn main() {
    println("${{"a": true}.count_keys()} ${{1: 2, 3: 4}.count_keys()}")
}
"#;

    assert_eq!(run_source(source), Ok("1 -2".to_string()));
}

#[test]
fn map_with_other_arguments_has_no_such_method() {
    let source = "impl Map<String, Int> {\n    fn biggest(self) -> Int {\n        0\n    }\n}\n\npub fn main() {\n    println(\"${{\"a\": \"b\"}.biggest()}\")\n}\n";

    assert_eq!(
        messages(source),
        ["`biggest` is a method of `Map<String, Int>`, not of `Map<String, String>`"]
    );
}

#[test]
fn impls_that_overlap_in_one_module_are_an_error() {
    let source = "impl<T> List {\n    fn first_or(self, other: T) -> T {\n        self[0] ?? other\n    }\n}\n\nimpl List<Int> {\n    fn first_or(self, other: Int) -> Int {\n        0\n    }\n}\n\npub fn main() {\n    println(\"a\")\n}\n";

    assert_eq!(
        messages(source),
        ["`first_or` is declared for overlapping types `List<T>` and `List<Int>`"]
    );
}

#[test]
fn impl_with_the_wrong_number_of_type_arguments_is_an_error() {
    let source = "impl Map<String> {\n    fn size(self) -> Int {\n        0\n    }\n}\n\npub fn main() {\n    println(\"a\")\n}\n";

    assert_eq!(
        messages(source),
        ["`impl Map` needs 2 type argument(s), found 1"]
    );
}

#[test]
fn list_with_an_unknown_element_type_matches_no_instantiation() {
    let source = format!(
        "{TOTALS}\npub fn main() {{\n    let xs = []\n    println(\"${{xs.total()}}\")\n}}\n"
    );

    assert_eq!(
        messages(&source),
        ["`total` is a method of `List<Int>` and `List<String>`, not of `List<?T0>`"]
    );
}

#[test]
fn impl_for_a_list_of_texts_is_written_in_rustscript_and_used_from_another_module() {
    let shouting = "pub fn unused() {\n}\n\nimpl List<String> {\n    pub fn shout_all(self) -> List<String> {\n        for s in self {\n            \"${s}!\"\n        }\n    }\n}\n";
    let main = "use shouting\n\npub fn main() {\n    let loud = [\"a\", \"b\"].shout_all()\n    println(\"${loud[0] ?? \"\"}${loud[1] ?? \"\"}\")\n}\n";
    let fixture = project(main, &[("app/src/shouting/shouting.rsx", shouting)]);

    assert_eq!(fixture.run(), Ok("a!b!".to_string()));
}

#[test]
fn list_of_numbers_has_no_method_of_an_impl_for_texts() {
    let shouting = "pub fn unused() {\n}\n\nimpl List<String> {\n    pub fn shout_all(self) -> List<String> {\n        for s in self {\n            \"${s}!\"\n        }\n    }\n}\n";
    let main = "use shouting\n\npub fn main() {\n    println(\"${[1].shout_all().len()}\")\n}\n";
    let fixture = project(main, &[("app/src/shouting/shouting.rsx", shouting)]);

    assert_eq!(
        fixture
            .check()
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>(),
        ["`shout_all` is a method of `List<String>`, not of `List<Int>`"]
    );
}

#[test]
fn modules_clash_only_for_the_instantiations_both_declare() {
    let ints = "pub fn unused() {\n}\n\nimpl List<Int> {\n    pub fn total(self) -> Int {\n        1\n    }\n}\n";
    let any = "pub fn unused() {\n}\n\nimpl<T> List {\n    pub fn total(self) -> Int {\n        2\n    }\n}\n";
    let main = "use ints\nuse any\n\npub fn main() {\n    println(\"${[\"a\"].total()}\")\n}\n";
    let fixture = project(
        main,
        &[
            ("app/src/ints/ints.rsx", ints),
            ("app/src/any/any.rsx", any),
        ],
    );
    let clash = "use ints\nuse any\n\npub fn main() {\n    println(\"${[1].total()}\")\n}\n";
    let clashing = project(
        clash,
        &[
            ("app/src/ints/ints.rsx", ints),
            ("app/src/any/any.rsx", any),
        ],
    );

    assert_eq!(
        (
            fixture.run(),
            clashing
                .check()
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect::<Vec<_>>()
        ),
        (
            Ok("2".to_string()),
            vec!["`total` of `List` comes from both `any` and `ints`".to_string()]
        )
    );
}

#[test]
fn std_sum_and_join_name_the_instantiations_they_exist_for() {
    let source = "use std/list\n\npub fn main() {\n    println(\"${[\"a\"].sum()} ${[1].join(\",\")}\")\n}\n";

    assert_eq!(
        messages(source),
        [
            "`sum` is a method of `List<Int>`, `List<Float>` and `List<Decimal>`, not of `List<String>`",
            "`join` is a method of `List<String>`, not of `List<Int>`"
        ]
    );
}

#[test]
fn impl_whose_arguments_are_only_its_own_parameters_is_written_without_them() {
    assert_eq!(
        messages("impl<T> List<T> {\n    fn second(self) -> T? {\n        self[1]\n    }\n}\n"),
        ["the type of an `impl` is written without type arguments"]
    );
}

#[test]
fn impl_with_one_fixed_argument_keeps_its_arguments() {
    assert_eq!(
        messages(
            "impl<V> Map<String, V> {\n    fn first_value(self) -> V? {\n        for (_, value) in self {\n            return Some(value)\n        }\n        None\n    }\n}\n"
        ),
        Vec::<String>::new()
    );
}
