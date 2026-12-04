//! A module can add methods to a built-in type: `impl String { pub fn shout(self) -> String { ... } }`.
//! A file uses them only when it has a `use` line for the module that
//! declares them, or is a file of that module.

use rsc_conformance::{ProjectFixture, check_source, run_source};

const APP: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

fn project(main: &str, modules: &[(&str, &str)]) -> ProjectFixture {
    let mut files = vec![("app/rsc.toml", APP), ("app/src/main.rsx", main)];
    files.extend_from_slice(modules);
    ProjectFixture::new(&files)
}

fn messages(fixture: &ProjectFixture) -> Vec<String> {
    fixture
        .check()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn helps(fixture: &ProjectFixture) -> Vec<String> {
    fixture
        .check()
        .into_iter()
        .map(|diagnostic| diagnostic.help.unwrap_or_default())
        .collect()
}

const LOUD: &str = "pub fn unused() {\n}\n\nimpl String {\n    pub fn shout(self) -> String {\n        \"${self}!\"\n    }\n}\n";
const MAIN_WITH_IMPORT: &str = "use loud\n\npub fn main() {\n    println(\"hi\".shout())\n}\n";
const MAIN_WITHOUT_IMPORT: &str = "pub fn main() {\n    println(\"hi\".shout())\n}\n";

#[test]
fn method_added_to_string_runs_in_a_file_that_imports_the_module() {
    let fixture = project(MAIN_WITH_IMPORT, &[("app/src/loud/loud.rsx", LOUD)]);

    assert_eq!(fixture.run(), Ok("hi!".to_string()));
}

#[test]
fn method_added_to_string_is_unknown_without_the_import() {
    let fixture = project(MAIN_WITHOUT_IMPORT, &[("app/src/loud/loud.rsx", LOUD)]);

    assert_eq!(
        (messages(&fixture), helps(&fixture)),
        (
            vec!["type `String` has no method `shout`".to_string()],
            vec!["`shout` comes from `loud`: add `use loud`".to_string()]
        )
    );
}

#[test]
fn any_use_line_of_the_module_makes_its_methods_usable() {
    let loud = format!("{LOUD}\npub struct Volume {{\n    pub level: Int,\n}}\n");
    let main = "use loud::{Volume}\n\npub fn main() {\n    let volume = Volume { level: 1 }\n    println(\"${\"hi\".shout()} ${volume.level}\")\n}\n";
    let fixture = project(main, &[("app/src/loud/loud.rsx", &loud)]);

    assert_eq!(fixture.run(), Ok("hi! 1".to_string()));
}

#[test]
fn method_without_pub_stays_in_its_module() {
    let loud = "pub fn unused() {\n}\n\nimpl String {\n    fn shout(self) -> String {\n        \"${self}!\"\n    }\n}\n";
    let fixture = project(MAIN_WITH_IMPORT, &[("app/src/loud/loud.rsx", loud)]);

    assert_eq!(
        helps(&fixture),
        ["`shout` is private to `loud`: declare it `pub` there"]
    );
}

#[test]
fn files_of_the_module_use_its_methods_without_pub_or_import() {
    let loud = "pub fn unused() {\n}\n\nimpl String {\n    fn shout(self) -> String {\n        \"${self}!\"\n    }\n}\n";
    let more =
        "pub fn twice(text: String) -> String {\n    \"${text.shout()}${text.shout()}\"\n}\n";
    let main = "use loud\n\npub fn main() {\n    println(loud::twice(\"a\"))\n}\n";
    let fixture = project(
        main,
        &[
            ("app/src/loud/loud.rsx", loud),
            ("app/src/loud/more.rsx", more),
        ],
    );

    assert_eq!(fixture.run(), Ok("a!a!".to_string()));
}

#[test]
fn module_cannot_declare_a_method_the_base_keeps() {
    let loud = "pub fn unused() {\n}\n\nimpl String {\n    pub fn len(self) -> Int {\n        0\n    }\n}\n";
    let fixture = project(
        MAIN_WITH_IMPORT.replace("hi\".shout()", "hi\"").as_str(),
        &[("app/src/loud/loud.rsx", loud)],
    );

    assert_eq!(
        messages(&fixture),
        ["`len` is a method of `String` in the base language: a module cannot declare it again"]
    );
}

#[test]
fn two_imported_modules_adding_the_same_method_clash_at_the_call() {
    let quiet = "pub fn unused() {\n}\n\nimpl String {\n    pub fn shout(self) -> String {\n        self\n    }\n}\n";
    let main = "use loud\nuse quiet\n\npub fn main() {\n    println(\"hi\".shout())\n}\n";
    let fixture = project(
        main,
        &[
            ("app/src/loud/loud.rsx", LOUD),
            ("app/src/quiet/quiet.rsx", quiet),
        ],
    );

    assert_eq!(
        messages(&fixture),
        ["`shout` of `String` comes from both `loud` and `quiet`"]
    );
}

#[test]
fn modules_adding_the_same_method_do_not_clash_when_only_one_is_imported() {
    let quiet = "pub fn unused() {\n}\n\nimpl String {\n    pub fn shout(self) -> String {\n        self\n    }\n}\n";
    let fixture = project(
        MAIN_WITH_IMPORT,
        &[
            ("app/src/loud/loud.rsx", LOUD),
            ("app/src/quiet/quiet.rsx", quiet),
        ],
    );

    assert_eq!(fixture.run(), Ok("hi!".to_string()));
}

#[test]
fn generic_extension_of_a_list_is_written_in_rustscript() {
    let source = r#"
impl<T> List {
    fn second(self) -> T? {
        self[1]
    }
}

pub fn main() {
    println("${[10, 20, 30].second() ?? 0} ${["a"].second() ?? "none"}")
}
"#;

    assert_eq!(run_source(source), Ok("20 none".to_string()));
}

#[test]
fn extension_of_a_map_has_both_type_parameters() {
    let source = r#"
impl<K, V> Map {
    fn size_twice(self) -> Int {
        self.len() * 2
    }
}

pub fn main() {
    println("${{"a": 1}.size_twice()}")
}
"#;

    assert_eq!(run_source(source), Ok("2".to_string()));
}

#[test]
fn extension_named_map_on_a_list_warns_to_use_for() {
    let source = "impl<T> List {\n    fn map(self, change: fn(T) -> T) -> List<T> {\n        for item in self {\n            change(item)\n        }\n    }\n}\n\npub fn main() {\n    println(\"${[1].map(fn(x) { x + 1 }).len()}\")\n}\n";

    assert_eq!(
        rsc_conformance::warnings_of_source(source)
            .into_iter()
            .map(|warning| warning.message)
            .collect::<Vec<_>>(),
        [
            "the usual way to change a list is `for`",
            "the usual way to change a list is `for`"
        ]
    );
}

#[test]
fn extension_without_self_is_an_error() {
    let source = "impl String {\n    fn shout() -> String {\n        \"!\"\n    }\n}\n\npub fn main() {\n    println(\"a\")\n}\n";

    assert_eq!(
        check_source(source)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>(),
        ["`shout` adds no method to `String`: it has no `self`"]
    );
}

#[test]
fn interface_on_a_built_in_type_is_an_error_that_says_to_wrap_it() {
    let source = "interface Shape {\n    fn area(self) -> Int\n}\n\nimpl Shape for Int {\n    fn area(self) -> Int {\n        self\n    }\n}\n";
    let diagnostics = rsc_conformance::check_source(source);

    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.message.clone(), diagnostic.help.clone()))
            .collect::<Vec<_>>(),
        [(
            "an interface is implemented by a struct or an enum, not by `Int`".to_string(),
            Some("wrap the value in a struct, as in `struct Wrapped { value: Int }`, and write `impl Shape for Wrapped`".to_string())
        )]
    );
}
