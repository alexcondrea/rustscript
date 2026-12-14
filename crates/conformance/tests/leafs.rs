//! A native leaf is a package like any other: its contract files are its
//! modules, a function it declares outside a capability is pure and called
//! through its module, and its types and capabilities are imported by name.

use rsc_conformance::{ProjectFixture, RepositoryProject};
use rsc_diagnostics::MODULE_SEPARATOR;
use rsc_pkg::LeafTransport;

const APP_TOML: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ntext = { path = \"../text\" }\n";
const LEAF_TOML: &str = "[package]\nname = \"text\"\nversion = \"0.1.0\"\nkind = \"leaf\"\n";

const CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub struct Stats {
    pub words: Int,
    pub letters: Int,
}

struct Draft {
    text: String,
}

pub fn shout(text: String) -> String

pub fn stats(text: String) -> Stats

pub fn number(text: String) -> Result<Int, Error>

fn secret() -> Int

pub capability Clipboard {
    fn copy(text: String) -> Int
}

capability Internal {
    fn poke() -> Int
}
"#;

const WORDS_CONTRACT: &str = r#"pub struct Word {
    pub text: String,
    pub length: Int,
}

pub fn split(text: String) -> List<Word>
"#;

/// The messages and helps of `rsc check` for an app that depends on the leaf
/// `text` (root contract and the module `words`) and has this `src/main.rsx`.
fn errors_of_main(main: &str) -> Vec<(String, String)> {
    errors_of(&[
        ("app/rsc.toml", APP_TOML),
        ("app/src/main.rsx", main),
        ("text/rsc.toml", LEAF_TOML),
        ("text/contract.rsx", CONTRACT),
        ("text/contract/words.rsx", WORDS_CONTRACT),
    ])
}

fn errors_of(files: &[(&str, &str)]) -> Vec<(String, String)> {
    ProjectFixture::new(files)
        .check()
        .into_iter()
        .map(|diagnostic| {
            assert!(
                !diagnostic.message.contains(MODULE_SEPARATOR),
                "internal name in {:?}",
                diagnostic.message
            );
            let help = diagnostic.help.unwrap_or_default();
            assert!(
                !help.contains(MODULE_SEPARATOR),
                "internal name in {help:?}"
            );
            (diagnostic.message, help)
        })
        .collect()
}

fn error(message: &str, help: &str) -> Vec<(String, String)> {
    vec![(message.to_string(), help.to_string())]
}

/// A leaf `text` with this root contract and nothing else.
fn errors_of_contract(contract: &str) -> Vec<(String, String)> {
    errors_of(&[
        ("app/rsc.toml", APP_TOML),
        ("app/src/main.rsx", "pub fn demo() -> Int {\n    1\n}\n"),
        ("text/rsc.toml", LEAF_TOML),
        ("text/contract.rsx", contract),
    ])
}

#[test]
fn plain_function_types_and_capability_of_a_leaf_check() {
    let main = r#"use text::{Stats, Clipboard, Error}
use text/words::{Word}
use std/list

fn count(input: String) -> Stats {
    text::stats(input)
}

fn sum(left: String, right: String) -> Result<Int, Error> {
    Ok(text::number(left)? + text::number(right)?)
}

fn paste(input: String) -> Int !Clipboard {
    Clipboard.copy(text::shout(input))
}

pub fn demo() -> String {
    let found: List<Word> = words::split("a bb")
    let shouts = for word in ["a", "b"] {
        text::shout(word)
    }
    "${count("a b").words} ${found.len()} ${shouts.join("")}"
}

test "the capability is replaced, the function is not" {
    let copied = mock Clipboard {
        copy(text) => text.len()
    } in {
        paste("abc")
    }
    assert_eq(copied, 3)
}
"#;

    assert_eq!(errors_of_main(main), Vec::new());
}

#[test]
fn function_of_a_leaf_in_the_braces_is_called_through_the_package() {
    let main = "use text::{Stats, shout}\n\npub fn demo() -> String {\n    shout(\"a\")\n}\n";

    assert_eq!(
        errors_of_main(main)[0],
        (
            "`shout` is a function: a function is not imported by name".to_string(),
            "call it through its module: `use text::{Stats}` and then `text::shout(...)`; the braces of a `use` line hold types and capabilities, never functions".to_string()
        )
    );
}

#[test]
fn function_of_a_leaf_without_a_use_line_names_the_line_to_add() {
    let main = "pub fn demo() -> String {\n    text::shout(\"a\")\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "module `text` is not imported in this file",
            "add `use text` at the top of the file; `text::shout(...)` then calls the function"
        )
    );
}

#[test]
fn function_of_a_leaf_called_with_a_dot_is_told_to_use_two_colons() {
    let main = "use text\n\npub fn demo() -> String {\n    text.shout(\"a\")\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`text` is a module: its functions are called with `::`",
            "write `text::shout(...)`"
        )
    );
}

#[test]
fn function_that_a_leaf_does_not_declare_lists_the_ones_it_has() {
    let main = "use text\n\npub fn demo() -> String {\n    text::whisper(\"a\")\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "module `text` has no function `whisper`",
            "`text` has the functions `number`, `shout` and `stats`"
        )
    );
}

#[test]
fn private_function_of_a_leaf_stays_in_its_contract() {
    let main = "use text\n\npub fn demo() -> Int {\n    text::secret()\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "function `secret` is private to module `text`",
            "only `pub` functions can be called from another contract: declare it `pub fn secret` in `text`"
        )
    );
}

#[test]
fn wrong_number_of_arguments_names_the_function_as_written() {
    let main = "use text\n\npub fn demo() -> String {\n    text::shout(\"a\", \"b\")\n}\n";

    assert_eq!(
        errors_of_main(main)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        vec!["`shout` expects 1 argument, found 2".to_string()]
    );
}

#[test]
fn capability_of_a_leaf_that_is_not_imported_names_the_use_line() {
    let main = "use text::{Stats}\n\nfn count(input: String) -> Stats {\n    text::stats(input)\n}\n\npub fn demo() -> Int !Clipboard {\n    Clipboard.copy(\"a\")\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "capability `Clipboard` is not imported in this file",
            "a capability of a package is imported by name, like a type: `use text::{Stats, Clipboard}`"
        )
    );
}

#[test]
fn capability_in_a_mock_is_imported_like_everywhere_else() {
    let main = "pub fn demo() -> Int {\n    1\n}\n\ntest \"mock\" {\n    let copied = mock Clipboard {\n        copy(text) => 1\n    } in {\n        2\n    }\n    assert_eq(copied, 2)\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "capability `Clipboard` is not imported in this file",
            "a capability of a package is imported by name, like a type: `use text::{Clipboard}`"
        )
    );
}

#[test]
fn name_that_a_leaf_does_not_have_lists_its_types_and_capabilities() {
    let main = "use text::{Clipbord}\n\npub fn demo() -> Int {\n    1\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "module `text` has no type or capability `Clipbord`",
            "`text` has `Clipboard`, `Error` and `Stats`: `use text::{Clipboard, Error, Stats}`"
        )
    );
}

#[test]
fn private_capability_of_a_leaf_cannot_be_imported() {
    let main = "use text::{Internal}\n\npub fn demo() -> Int {\n    1\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`Internal` is private to module `text`",
            "only `pub` items are visible outside their contract: declare it `pub capability Internal` in `text`"
        )
    );
}

#[test]
fn private_type_of_a_leaf_cannot_be_imported() {
    let main = "use text::{Draft}\n\npub fn demo() -> Int {\n    1\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`Draft` is private to module `text`",
            "only `pub` items are visible outside their contract: declare it `pub struct Draft` in `text`"
        )
    );
}

#[test]
fn type_of_a_leaf_is_not_known_without_its_import() {
    let main = "use text\n\npub fn demo() -> Int {\n    let counted: Stats = text::stats(\"a\")\n    counted.words\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`Stats` is not defined in this module",
            "`Stats` is a type of module `text`: import it by name with `use text::{Stats}`"
        )
    );
}

#[test]
fn type_of_a_leaf_module_written_through_the_module_is_imported_by_name() {
    let main = "use text/words\n\npub fn demo() -> Int {\n    let found: List<words::Word> = words::split(\"a\")\n    found.len()\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`words::Word` is a type: a type is imported by name",
            "write `Word` and import it with `use text/words::{Word}`"
        )
    );
}

#[test]
fn module_that_a_leaf_does_not_have_lists_its_modules() {
    let main = "use text/letters\n\npub fn demo() -> Int {\n    1\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "package `text` has no module `letters`",
            "`text` has the module `words`: `use text/words`"
        )
    );
}

#[test]
fn mock_of_a_leaf_module_says_that_only_a_capability_is_mocked() {
    let main = "use text\n\npub fn demo() -> Int {\n    1\n}\n\ntest \"mock\" {\n    let shouted = mock text {\n        shout(text) => \"X\"\n    } in {\n        text::shout(\"a\")\n    }\n    assert_eq(shouted, \"A\")\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`text` is a module, not a capability",
            "only the methods of a capability can be replaced in a test, as in `mock Clipboard { ... } in { ... }`; a function of a module is called as it is"
        )
    );
}

#[test]
fn mock_of_a_plain_function_says_that_it_is_no_capability() {
    let main = "use text\n\npub fn demo() -> Int {\n    1\n}\n\ntest \"mock\" {\n    let shouted = mock shout {\n        shout(text) => \"X\"\n    } in {\n        text::shout(\"a\")\n    }\n    assert_eq(shouted, \"A\")\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`shout` is a function of module `text`, not a capability",
            "only the methods of a capability can be replaced in a test, as in `mock Clipboard { ... } in { ... }`; a function of a module is called as it is"
        )
    );
}

#[test]
fn mock_of_a_module_of_a_leaf_without_capabilities_says_its_functions_are_pure() {
    let main = "use text/words\n\npub fn demo() -> Int {\n    1\n}\n\ntest \"mock\" {\n    let found = mock words {\n        split(text) => []\n    } in {\n        words::split(\"a\").len()\n    }\n    assert_eq(found, 1)\n}\n";

    assert_eq!(
        errors_of_main(main),
        error(
            "`words` is a module, not a capability",
            "only the methods of a capability can be replaced in a test; a plain function of a leaf is pure, so a test calls it as it is"
        )
    );
}

#[test]
fn effect_on_a_function_outside_a_capability_is_an_error() {
    assert_eq!(
        errors_of_contract(
            "pub fn copy(text: String) -> Int !Clipboard\n\npub capability Clipboard {\n    fn paste() -> String\n}\n"
        ),
        error(
            "function `copy` is declared outside a capability and cannot have the effect `!Clipboard`",
            "an effect belongs to a capability: declare it as `capability Clipboard { fn copy(...) }`; a function outside a capability is pure"
        )
    );
}

#[test]
fn type_parameter_on_a_function_outside_a_capability_is_an_error() {
    assert_eq!(
        errors_of_contract("pub fn first<T>(items: List<T>) -> T?\n"),
        error(
            "function `first` is declared outside a capability and cannot have a type parameter",
            "the library answers in JSON, and what it is read into has to be known at the call: declare it in a capability, where a call names the type (`Capability.first<Row>(...)`), or give it a concrete return type"
        )
    );
}

#[test]
fn leaf_needs_no_capability_and_no_leaf_section() {
    assert_eq!(
        errors_of(&[
            ("app/rsc.toml", APP_TOML),
            (
                "app/src/main.rsx",
                "use text\n\npub fn demo() -> String {\n    text::shout(\"a\")\n}\n"
            ),
            ("text/rsc.toml", LEAF_TOML),
            (
                "text/contract.rsx",
                "pub fn shout(text: String) -> String\n"
            ),
        ]),
        Vec::new()
    );
}

#[test]
fn leaf_with_modules_needs_no_root_contract() {
    assert_eq!(
        errors_of(&[
            ("app/rsc.toml", APP_TOML),
            (
                "app/src/main.rsx",
                "use text/words::{Word}\n\npub fn demo() -> Int {\n    let found: List<Word> = words::split(\"a\")\n    found.len()\n}\n"
            ),
            ("text/rsc.toml", LEAF_TOML),
            ("text/contract/words.rsx", WORDS_CONTRACT),
        ]),
        Vec::new()
    );
}

#[test]
fn root_of_a_leaf_without_a_root_contract_points_to_its_modules() {
    assert_eq!(
        errors_of(&[
            ("app/rsc.toml", APP_TOML),
            (
                "app/src/main.rsx",
                "use text\n\npub fn demo() -> Int {\n    1\n}\n"
            ),
            ("text/rsc.toml", LEAF_TOML),
            ("text/contract/words.rsx", WORDS_CONTRACT),
        ]),
        error(
            "package `text` has no root contract",
            "its code is in the module `words`: `use text/words`"
        )
    );
}

#[test]
fn leaf_without_any_contract_is_an_error() {
    let errors = errors_of(&[
        ("app/rsc.toml", APP_TOML),
        ("app/src/main.rsx", "pub fn demo() -> Int {\n    1\n}\n"),
        ("text/rsc.toml", LEAF_TOML),
    ]);

    assert!(
        errors[0].0.starts_with("leaf package `text` contract `")
            && errors[0].0.ends_with("contract.rsx` not found"),
        "{errors:?}"
    );
}

#[test]
fn capability_named_in_the_manifest_must_be_declared() {
    let errors = errors_of(&[
        ("app/rsc.toml", APP_TOML),
        ("app/src/main.rsx", "pub fn demo() -> Int {\n    1\n}\n"),
        (
            "text/rsc.toml",
            "[package]\nname = \"text\"\nversion = \"0.1.0\"\nkind = \"leaf\"\n\n[leaf]\ncapability = \"Clipboard\"\n",
        ),
        (
            "text/contract.rsx",
            "pub fn shout(text: String) -> String\n",
        ),
    ]);

    assert_eq!(
        errors,
        error(
            "leaf package `text` names `capability = \"Clipboard\"` under `[leaf]`, but no contract of it declares `capability Clipboard`",
            ""
        )
    );
}

#[test]
fn contract_file_that_is_not_a_name_cannot_be_a_module() {
    let errors = errors_of(&[
        ("app/rsc.toml", APP_TOML),
        ("app/src/main.rsx", "pub fn demo() -> Int {\n    1\n}\n"),
        ("text/rsc.toml", LEAF_TOML),
        ("text/contract/word-list.rsx", WORDS_CONTRACT),
    ]);

    assert_eq!(
        errors,
        error(
            "contract `contract/word-list.rsx` cannot be a module: `word-list` is not a name. A contract file of a leaf is a module and is called by its name (`use word-list`), so it is written like a function name: letters, digits and `_`, and not a keyword",
            ""
        )
    );
}

#[test]
fn two_leafs_share_one_error_type() {
    let main = r#"use text::{Error}
use digits

pub fn demo() -> Result<Int, Error> {
    Ok(text::number("1")? + digits::parse("2")?)
}
"#;

    assert_eq!(
        errors_of(&[
            (
                "app/rsc.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ntext = { path = \"../text\" }\ndigits = { path = \"../digits\" }\n"
            ),
            ("app/src/main.rsx", main),
            ("text/rsc.toml", LEAF_TOML),
            ("text/contract.rsx", CONTRACT),
            (
                "digits/rsc.toml",
                "[package]\nname = \"digits\"\nversion = \"0.1.0\"\nkind = \"leaf\"\n"
            ),
            (
                "digits/contract.rsx",
                "pub struct Error {\n    pub message: String,\n}\n\npub fn parse(text: String) -> Result<Int, Error>\n"
            ),
        ]),
        Vec::new()
    );
}

#[test]
fn pure_package_cannot_depend_on_a_leaf() {
    let errors = errors_of(&[
        (
            "app/rsc.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\nhelpers = { path = \"../helpers\" }\n",
        ),
        ("app/src/main.rsx", "pub fn demo() -> Int {\n    1\n}\n"),
        (
            "helpers/rsc.toml",
            "[package]\nname = \"helpers\"\nversion = \"0.1.0\"\nkind = \"pure\"\n\n[dependencies]\ntext = { path = \"../text\" }\n",
        ),
        (
            "helpers/src/helpers.rsx",
            "pub fn one() -> Int {\n    1\n}\n",
        ),
        ("text/rsc.toml", LEAF_TOML),
        (
            "text/contract.rsx",
            "pub fn shout(text: String) -> String\n",
        ),
    ]);

    assert_eq!(
        errors,
        error(
            "security error: pure package `helpers` cannot depend on capability leaf `text`",
            ""
        )
    );
}

#[test]
fn plain_functions_of_a_leaf_and_of_its_module_run() {
    let project = RepositoryProject::with_leafs("text_app");

    assert_eq!(project.run(), Ok("HI 3/11 bbb AB abab ababab".to_string()));
}

#[test]
fn tests_call_the_plain_functions_of_a_leaf_without_a_mock() {
    let project = RepositoryProject::with_leafs("text_app");

    let failed: Vec<(String, Option<String>)> = project
        .run_tests()
        .unwrap()
        .into_iter()
        .filter(|(_, error)| error.is_some())
        .collect();

    assert_eq!(failed, Vec::new());
}

#[test]
fn leaf_without_a_capability_registers_none() {
    let project = RepositoryProject::with_leafs("text_app").load().unwrap();

    assert_eq!(
        (
            project.leafs[0].capabilities.clone(),
            project.leafs[0].interface,
            project.leafs[0].transport
        ),
        (Vec::<String>::new(), 2, LeafTransport::Wire)
    );
}

#[test]
fn error_the_library_returns_as_not_found_arrives_with_its_kind() {
    let project = RepositoryProject::with_leafs("text_app");

    assert_eq!(
        project.call("kind_of_a_lookup_that_finds_nothing"),
        Ok("NotFound".to_string())
    );
}

#[test]
fn error_of_a_reply_without_a_kind_is_internal() {
    let project = RepositoryProject::with_leafs("text_app");

    assert_eq!(
        project.call("kind_of_a_sum_that_is_no_number"),
        Ok("Internal".to_string())
    );
}

#[test]
fn function_that_the_library_lacks_fails_with_the_call_as_written() {
    let project = RepositoryProject::with_leafs("text_app");

    assert_eq!(
        project.call("call_missing"),
        Err("text_leaf::missing: the leaf library has no function `missing`".to_string())
    );
}

#[test]
fn error_of_a_function_without_a_result_fails_with_the_call_as_written() {
    let project = RepositoryProject::with_leafs("text_app");

    assert_eq!(
        project.call("call_broken"),
        Err("text_leaf::broken: cannot handle `x`".to_string())
    );
}

#[test]
fn capabilities_of_the_root_and_of_a_module_of_one_leaf_run() {
    let project = RepositoryProject::with_leafs("shop_app");

    assert_eq!(
        project.run(),
        Ok("[pen] left 6 printed 1 gross 119; only 6 of `pen` left; 6".to_string())
    );
}

#[test]
fn capabilities_of_one_leaf_are_mocked_one_by_one() {
    let project = RepositoryProject::with_leafs("shop_app");

    assert_eq!(
        project.run_tests(),
        Ok(vec![(
            "the capabilities of two modules of a leaf are replaced one by one".to_string(),
            None
        )])
    );
}

#[test]
fn leaf_lists_the_capabilities_of_all_its_contracts() {
    let project = RepositoryProject::with_leafs("shop_app").load().unwrap();

    assert_eq!(project.leafs[0].capabilities, ["Stock", "Printer"]);
}

#[test]
fn leaf_library_without_an_interface_symbol_still_runs() {
    let project = RepositoryProject::with_leafs("legacy_app");

    let leaf = &project.load().unwrap().leafs[0];

    assert_eq!(
        (leaf.interface, leaf.transport, project.run()),
        (1, LeafTransport::Json, Ok("cba".to_string()))
    );
}

#[test]
fn capability_of_an_older_leaf_library_is_mocked() {
    let project = RepositoryProject::with_leafs("legacy_app");

    assert_eq!(
        project.run_tests(),
        Ok(vec![(
            "the capability of an older leaf is replaced in a test".to_string(),
            None
        )])
    );
}

#[test]
fn error_of_a_leaf_is_the_standard_error_with_its_kind() {
    let main = r#"use text::{Error}
use std/json::{ErrorKind}

pub fn demo() -> Bool {
    match text::number("x") {
        Ok(_) => false,
        Err(error) => error.kind == ErrorKind::Internal,
    }
}
"#;

    assert_eq!(errors_of_main(main), Vec::new());
}

/// What the functions of `bytes_app` and `bytes_json_app` answer: a
/// megabyte of `Bytes` there and back, a struct and an enum as answer and
/// as argument, and an error of kind `NotFound`.
const BYTES_ANSWERS: [(&str, &str); 6] = [
    ("megabyte_there_and_back", "1048576 true ba"),
    ("digest_of_a_megabyte", "1048576 97 98"),
    ("shapes", "empty, run 97x3, mixed 2"),
    ("levels", "low high"),
    ("lookups", "found 1; NotFound no entry `two`"),
    ("arguments", "3 times 97; Mixed; 2 3 4"),
];

fn answers_of(app: &str) -> Vec<(String, Result<String, String>)> {
    let project = RepositoryProject::with_leafs(app);
    BYTES_ANSWERS
        .iter()
        .map(|(name, _)| (name.to_string(), project.call(name)))
        .collect()
}

fn expected_bytes_answers() -> Vec<(String, Result<String, String>)> {
    BYTES_ANSWERS
        .iter()
        .map(|(name, answer)| (name.to_string(), Ok(answer.to_string())))
        .collect()
}

#[test]
fn leaf_built_with_this_sdk_is_called_over_the_wire() {
    let project = RepositoryProject::with_leafs("bytes_app").load().unwrap();

    assert_eq!(project.leafs[0].transport, LeafTransport::Wire);
}

#[test]
fn bytes_structs_enums_and_errors_cross_the_wire() {
    assert_eq!(answers_of("bytes_app"), expected_bytes_answers());
}

#[test]
fn leaf_built_before_the_wire_is_called_with_json() {
    let project = RepositoryProject::with_leafs("bytes_json_app")
        .load()
        .unwrap();

    assert_eq!(
        (project.leafs[0].interface, project.leafs[0].transport),
        (2, LeafTransport::Json)
    );
}

#[test]
fn bytes_structs_enums_and_errors_cross_json_to_an_older_library() {
    assert_eq!(answers_of("bytes_json_app"), expected_bytes_answers());
}

#[test]
fn apps_over_the_wire_and_over_json_run_the_same_source() {
    let source = |app: &str| {
        std::fs::read_to_string(
            RepositoryProject::with_leafs(app)
                .dir()
                .join("src/main.rsx"),
        )
        .unwrap()
    };

    assert_eq!(source("bytes_app"), source("bytes_json_app"));
}
