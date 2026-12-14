//! A folder under `src/` is a module. What the module rules reject, and what
//! each error tells the author to write instead.

use rsc_conformance::{ProjectFixture, check_source};

const INVOICE: &str = r#"use std/list

pub struct Invoice {
    pub id: Int,
    pub amount: Int,
}

pub enum Status {
    Open,
    Paid,
}

struct Row {
    id: Int,
}

pub fn total(amounts: List<Int>) -> Int {
    amounts.sum() + fee()
}

fn fee() -> Int {
    1
}
"#;

const PARCEL: &str = r#"use std/list

pub struct Parcel {
    pub weight: Int,
}

pub fn total(weights: List<Int>) -> Int {
    weights.sum()
}

pub fn heaviest(weights: List<Int>) -> Int {
    weights.fold(0, fn(most, weight) { if weight > most { weight } else { most } })
}
"#;

const RATES: &str = "pub fn rate() -> Int {\n    19\n}\n";

const LABELS_TOML: &str = "[package]\nname = \"labels\"\nversion = \"0.1.0\"\nkind = \"pure\"\n";
const APP_WITH_LABELS: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\nlabels = { path = \"../labels\" }\n";
const LABELS: &str = "pub struct Label {\n    pub text: String,\n}\n\npub fn shown(text: String) -> String {\n    \"[${text}]\"\n}\n";
const BADGE: &str = "pub struct Badge {\n    pub label: String,\n}\n\npub fn badge(text: String) -> Badge {\n    Badge { label: text }\n}\n";

/// The messages and helps of `rsc check` for an app with the modules
/// `billing`, `billing/tax` and `shipping` and the given `src/main.rsx`.
fn errors_of_main(main: &str) -> Vec<(String, String)> {
    errors_of(&[
        ("app/src/main.rsx", main),
        ("app/src/billing/invoice.rsx", INVOICE),
        ("app/src/billing/tax/rates.rsx", RATES),
        ("app/src/shipping/parcel.rsx", PARCEL),
    ])
}

/// The same for an app that depends on the package `labels`, which has code
/// directly in `src/` and a module `render`.
fn errors_of_main_with_package(main: &str) -> Vec<(String, String)> {
    errors_of(&[
        ("app/rsc.toml", APP_WITH_LABELS),
        ("app/src/main.rsx", main),
        ("labels/rsc.toml", LABELS_TOML),
        ("labels/src/labels.rsx", LABELS),
        ("labels/src/render/badge.rsx", BADGE),
    ])
}

fn errors_of(files: &[(&str, &str)]) -> Vec<(String, String)> {
    ProjectFixture::new(files)
        .check()
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

fn error(message: &str, help: &str) -> Vec<(String, String)> {
    vec![(message.to_string(), help.to_string())]
}

fn main_with(imports: &str, body: &str) -> String {
    format!("{imports}\n\nfn main() {{\n    {body}\n}}\n")
}

// --- `use` lines ---

#[test]
fn function_in_the_braces_of_a_use_line_is_called_through_the_module() {
    assert_eq!(
        errors_of_main(&main_with("use billing::{total}", "println(\"ok\")")),
        error(
            "`total` is a function: a function is not imported by name",
            "call it through its module: `use billing` and then `billing::total(...)`; the braces of a `use` line hold types and capabilities, never functions"
        )
    );
}

#[test]
fn function_next_to_a_type_in_the_braces_keeps_the_type_in_the_help() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing::{Invoice, total}",
            "println(\"ok\")"
        )),
        error(
            "`total` is a function: a function is not imported by name",
            "call it through its module: `use billing::{Invoice}` and then `billing::total(...)`; the braces of a `use` line hold types and capabilities, never functions"
        )
    );
}

#[test]
fn import_of_a_private_type_says_where_to_make_it_public() {
    assert_eq!(
        errors_of_main(&main_with("use billing::{Row}", "println(\"ok\")")),
        error(
            "`Row` is private to module `billing`",
            "only `pub` items are visible outside their folder: declare it `pub struct Row` in `billing`"
        )
    );
}

#[test]
fn import_of_a_type_the_module_does_not_have_lists_its_types() {
    assert_eq!(
        errors_of_main(&main_with("use billing::{Invoce}", "println(\"ok\")")),
        error(
            "module `billing` has no type `Invoce`",
            "`billing` has `Invoice` and `Status`: `use billing::{Invoice, Status}`"
        )
    );
}

#[test]
fn import_of_a_type_from_a_module_without_public_types_names_the_call_form() {
    assert_eq!(
        errors_of_main(&main_with("use billing/tax::{Rate}", "println(\"ok\")")),
        error(
            "module `billing/tax` has no type `Rate`",
            "`billing/tax` has no public types; its functions are called as `tax::name(...)` after `use billing/tax`"
        )
    );
}

#[test]
fn import_of_a_module_that_does_not_exist_lists_the_modules() {
    assert_eq!(
        errors_of_main(&main_with("use payments", "println(\"ok\")")),
        error(
            "`payments` is neither a module of this project, a package it declares nor a standard module",
            "a module is a folder with `.rsx` files in the source folder (there are `billing`, `billing/tax` and `shipping`); a package is imported by the name it has under `[dependencies]` in `rsc.toml`; built-in types and functions need no import"
        )
    );
}

#[test]
fn import_of_a_module_in_a_project_without_folders_says_there_is_none() {
    assert_eq!(
        errors_of(&[(
            "app/src/main.rsx",
            &main_with("use payments", "println(\"ok\")")
        )]),
        error(
            "`payments` is neither a module of this project, a package it declares nor a standard module",
            "a module is a folder with `.rsx` files in the source folder (there is none yet); a package is imported by the name it has under `[dependencies]` in `rsc.toml`; built-in types and functions need no import"
        )
    );
}

#[test]
fn import_of_the_root_module_is_an_error() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            (
                "app/src/billing/invoice.rsx",
                "use app\n\npub fn total() -> Int {\n    1\n}\n"
            ),
        ]),
        error(
            "the root module cannot be imported",
            "the files directly in the source folder are the entry of the package, and its folders cannot use them: move what is shared into a folder, for example `src/shared/`, and import that module with `use shared`"
        )
    );
}

#[test]
fn import_of_the_module_of_the_file_is_an_error() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            ("app/src/billing/invoice.rsx", INVOICE),
            (
                "app/src/billing/fees.rsx",
                "use billing\n\npub fn double_fee() -> Int {\n    fee() * 2\n}\n"
            ),
        ]),
        error(
            "`billing` is the module of this file",
            "the files of one folder see each other without `use`: remove this line and write the names without the module in front"
        )
    );
}

#[test]
fn second_use_line_for_a_module_says_to_merge_the_two() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing::{Invoice}\nuse billing::{Status}",
            "println(\"ok\")"
        )),
        error(
            "module `billing` is imported twice in this file",
            "a module has one `use` line per file: merge the two into `use billing::{Invoice, Status}`"
        )
    );
}

#[test]
fn sub_folder_behind_double_colon_names_the_slash_form() {
    assert_eq!(
        errors_of_main(&main_with("use billing::tax", "println(\"ok\")")),
        error(
            "`tax` is a module inside `billing`, not an item of it",
            "a module path is written with `/`: `use billing/tax`, then `tax::name(...)`"
        )
    );
}

#[test]
fn two_imported_modules_with_one_last_name_are_an_error() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                &main_with("use billing/tax\nuse shipping/tax", "println(\"ok\")")
            ),
            ("app/src/billing/tax/rates.rsx", RATES),
            ("app/src/shipping/tax/rates.rsx", RATES),
        ]),
        error(
            "`tax` names two modules in this file: `billing/tax` and `shipping/tax`",
            "a module is called by the last part of its path (`tax::name(...)`), so two modules with the same folder name cannot be used in one file: rename one of the folders"
        )
    );
}

#[test]
fn two_imported_types_with_one_name_are_an_error() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                &main_with(
                    "use billing::{Invoice}\nuse archive::{Invoice}",
                    "println(\"ok\")"
                )
            ),
            ("app/src/billing/invoice.rsx", INVOICE),
            (
                "app/src/archive/invoice.rsx",
                "pub struct Invoice {\n    pub year: Int,\n}\n"
            ),
        ]),
        error(
            "`Invoice` is imported from both `billing` and `archive`",
            "two types with one name cannot be used in one file: give one of them another name"
        )
    );
}

#[test]
fn imported_type_with_the_name_of_a_type_of_the_module_is_an_error() {
    assert_eq!(
        errors_of_main(
            "use billing::{Invoice}\n\nstruct Invoice {\n    year: Int,\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
        ),
        error(
            "`Invoice` is imported from `billing` and also defined in this module",
            "two types with one name cannot be used in one file: give one of them another name"
        )
    );
}

#[test]
fn import_of_a_built_in_type_in_a_project_says_it_needs_no_import() {
    let errors = errors_of_main(&main_with("use decimal::Decimal", "println(\"ok\")"));

    assert_eq!(
        errors
            .iter()
            .map(|(message, _)| message.as_str())
            .collect::<Vec<_>>(),
        ["`Decimal` is a built-in type and needs no import"]
    );
}

#[test]
fn names_of_a_standard_module_are_checked_in_a_project() {
    assert_eq!(
        errors_of_main(&main_with("use std/sql::{Sql, Query}", "println(\"ok\")")),
        error(
            "`std/sql` has no item `Query`",
            "`std/sql` has `Error`, `ErrorKind` and `Sql`: `use std/sql::{Error, ErrorKind, Sql}`"
        )
    );
}

#[test]
fn module_a_package_does_not_have_lists_its_modules() {
    assert_eq!(
        errors_of_main_with_package(&main_with("use labels/print", "println(\"ok\")")),
        error(
            "package `labels` has no module `print`",
            "`labels` has the module `render`: `use labels/render`"
        )
    );
}

#[test]
fn package_without_code_in_its_source_folder_names_its_modules() {
    assert_eq!(
        errors_of(&[
            ("app/rsc.toml", APP_WITH_LABELS),
            (
                "app/src/main.rsx",
                &main_with("use labels", "println(\"ok\")")
            ),
            ("labels/rsc.toml", LABELS_TOML),
            ("labels/src/render/badge.rsx", BADGE),
        ]),
        error(
            "package `labels` has no code directly in its source folder",
            "its code is in the module `render`: `use labels/render`"
        )
    );
}

#[test]
fn function_of_a_package_in_the_braces_is_called_through_the_package() {
    assert_eq!(
        errors_of_main_with_package(&main_with("use labels::{Label, shown}", "println(\"ok\")")),
        error(
            "`shown` is a function: a function is not imported by name",
            "call it through its module: `use labels::{Label}` and then `labels::shown(...)`; the braces of a `use` line hold types and capabilities, never functions"
        )
    );
}

// --- names in code ---

#[test]
fn function_of_another_module_without_the_module_shows_use_line_and_call() {
    assert_eq!(
        errors_of_main(&main_with("", "println(\"${heaviest([1, 2])}\")")),
        error(
            "`heaviest` is not defined in this module",
            "`heaviest` is a function of module `shipping`: add `use shipping` and call it as `shipping::heaviest(...)`"
        )
    );
}

#[test]
fn function_of_an_imported_module_without_the_module_shows_the_call() {
    assert_eq!(
        errors_of_main(&main_with(
            "use shipping::{Parcel}",
            "println(\"${heaviest([1, 2])}\")"
        )),
        error(
            "`heaviest` is not defined in this module",
            "`heaviest` is a function of module `shipping`: call it as `shipping::heaviest(...)`"
        )
    );
}

#[test]
fn function_that_two_modules_have_shows_both_calls() {
    assert_eq!(
        errors_of_main(&main_with("use billing", "println(\"${total([1, 2])}\")")),
        error(
            "`total` is not defined in this module",
            "`total` is a function of the modules `billing` and `shipping`: call `billing::total(...)` or `shipping::total(...)`, after `use shipping`"
        )
    );
}

#[test]
fn private_function_of_another_module_without_the_module_says_it_is_private() {
    assert_eq!(
        errors_of_main(&main_with("", "println(\"${fee()}\")")),
        error(
            "`fee` is private to module `billing`",
            "only `pub` items are visible outside their folder: declare it `pub fn fee` in `billing`, then `use billing` and call `billing::fee(...)`"
        )
    );
}

#[test]
fn function_of_a_nested_module_is_called_by_the_last_folder() {
    assert_eq!(
        errors_of_main(&main_with("", "println(\"${rate()}\")")),
        error(
            "`rate` is not defined in this module",
            "`rate` is a function of module `billing/tax`: add `use billing/tax` and call it as `tax::rate(...)`"
        )
    );
}

#[test]
fn type_of_another_module_without_import_shows_the_use_line() {
    assert_eq!(
        errors_of_main(&main_with(
            "",
            "let parcel: Parcel = Parcel { weight: 2 }\n    println(\"${parcel}\")"
        )),
        vec![
            (
                "`Parcel` is not defined in this module".to_string(),
                "`Parcel` is a type of module `shipping`: import it by name with `use shipping::{Parcel}`".to_string()
            );
            2
        ]
    );
}

#[test]
fn type_of_an_imported_module_is_added_to_its_use_line() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing::{Invoice}",
            "let status: Status = Status::Open\n    println(\"${status}\")"
        )),
        vec![
            (
                "`Status` is not defined in this module".to_string(),
                "`Status` is a type of module `billing`: import it by name with `use billing::{Invoice, Status}`".to_string()
            ),
            (
                "`Status` is not defined in this module".to_string(),
                "`Status` is a type of module `billing`: import it by name with `use billing::{Invoice, Status}`".to_string()
            ),
        ]
    );
}

#[test]
fn function_of_a_package_without_the_package_shows_use_line_and_call() {
    assert_eq!(
        errors_of_main_with_package(&main_with("", "println(shown(\"ok\"))")),
        error(
            "`shown` is not defined in this module",
            "`shown` is a function of module `labels`: add `use labels` and call it as `labels::shown(...)`"
        )
    );
}

#[test]
fn function_of_a_module_of_a_package_shows_the_package_path() {
    assert_eq!(
        errors_of_main_with_package(&main_with("", "println(\"${badge(\"ok\")}\")")),
        error(
            "`badge` is not defined in this module",
            "`badge` is a function of module `labels/render`: add `use labels/render` and call it as `render::badge(...)`"
        )
    );
}

#[test]
fn type_written_through_its_module_is_imported_by_name() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing",
            "let count = billing::total([1])\n    let status: billing::Status = Status::Open\n    println(\"${count} ${status}\")"
        )),
        vec![
            (
                "`billing::Status` is a type: a type is imported by name".to_string(),
                "write `Status` and import it with `use billing::{Status}`".to_string()
            ),
            (
                "`Status` is not defined in this module".to_string(),
                "`Status` is a type of module `billing`: import it by name with `use billing::{Status}`".to_string()
            ),
        ]
    );
}

#[test]
fn constructor_written_through_its_module_is_one_error() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing",
            "println(\"${billing::Invoice { id: 1, amount: 2 }}\")"
        )),
        error(
            "`billing::Invoice` is a type: a type is imported by name",
            "write `Invoice` and import it with `use billing::{Invoice}`"
        )
    );
}

#[test]
fn variant_written_through_its_module_is_one_error() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing",
            "println(\"${billing::Status::Paid}\")"
        )),
        error(
            "`billing::Status` is a type: a type is imported by name",
            "write `Status` and import it with `use billing::{Status}`"
        )
    );
}

#[test]
fn dot_after_a_module_names_the_double_colon_call() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing",
            "println(\"${billing.total([1, 2])}\")"
        )),
        error(
            "`billing` is a module: its functions are called with `::`",
            "write `billing::total(...)`"
        )
    );
}

#[test]
fn dot_after_a_module_that_is_not_imported_names_the_use_line_too() {
    assert_eq!(
        errors_of_main(&main_with("", "println(\"${billing.total([1, 2])}\")")),
        error(
            "`billing` is a module: its functions are called with `::`",
            "add `use billing` at the top of the file and write `billing::total(...)`"
        )
    );
}

#[test]
fn call_into_a_module_that_is_not_imported_names_the_use_line() {
    assert_eq!(
        errors_of_main(&main_with("", "println(\"${tax::rate()}\")")),
        error(
            "module `billing/tax` is not imported in this file",
            "add `use billing/tax` at the top of the file; `tax::rate(...)` then calls the function"
        )
    );
}

#[test]
fn function_of_the_own_module_written_through_the_module_is_an_error() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            ("app/src/billing/invoice.rsx", INVOICE),
            (
                "app/src/billing/fees.rsx",
                "pub fn double_fee() -> Int {\n    billing::fee() * 2\n}\n"
            ),
        ]),
        error(
            "`billing::fee` is a function of this module",
            "write `fee(...)`: the files of one folder see each other without the module in front"
        )
    );
}

#[test]
fn private_function_called_through_its_module_says_it_is_private() {
    assert_eq!(
        errors_of_main(&main_with("use billing", "println(\"${billing::fee()}\")")),
        error(
            "function `fee` is private to module `billing`",
            "only `pub` functions can be called from another folder: declare it `pub fn fee` in `billing`"
        )
    );
}

#[test]
fn function_a_module_does_not_have_lists_its_functions() {
    assert_eq!(
        errors_of_main(&main_with(
            "use shipping",
            "println(\"${shipping::lightest([1, 2])}\")"
        )),
        error(
            "module `shipping` has no function `lightest`",
            "`shipping` has the functions `heaviest` and `total`"
        )
    );
}

#[test]
fn module_used_as_a_value_is_an_error() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing",
            "let module = billing\n    println(\"ok\")"
        )),
        error(
            "`billing` is a module, not a value",
            "its functions are called as `billing::name(...)`"
        )
    );
}

#[test]
fn function_of_the_root_module_cannot_be_called_from_a_folder() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                "fn helper() -> Int {\n    1\n}\n\nfn main() {\n    println(\"${helper()}\")\n}\n"
            ),
            (
                "app/src/billing/invoice.rsx",
                "pub fn total() -> Int {\n    helper() + helper()\n}\n"
            ),
        ]),
        error(
            "`helper` is defined in the root module, which folders cannot use",
            "the files directly in the source folder are the entry of the package, and its folders cannot use them: move what is shared into a folder, for example `src/shared/`, and import that module with `use shared`"
        )
    );
}

#[test]
fn type_of_the_root_module_cannot_be_used_from_a_folder() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                "struct Config {\n    pub fee: Int,\n}\n\nfn main() {\n    println(\"${Config { fee: 1 }}\")\n}\n"
            ),
            (
                "app/src/billing/invoice.rsx",
                "pub fn total(config: Config) -> Int {\n    config.fee\n}\n"
            ),
        ]),
        error(
            "`Config` is defined in the root module, which folders cannot use",
            "the files directly in the source folder are the entry of the package, and its folders cannot use them: move what is shared into a folder, for example `src/shared/`, and import that module with `use shared`"
        )
    );
}

#[test]
fn function_of_the_root_module_of_a_package_cannot_be_called_from_its_folders() {
    assert_eq!(
        errors_of(&[
            ("app/rsc.toml", APP_WITH_LABELS),
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            ("labels/rsc.toml", LABELS_TOML),
            ("labels/src/labels.rsx", LABELS),
            (
                "labels/src/render/badge.rsx",
                "pub fn badge(text: String) -> String {\n    shown(text)\n}\n"
            ),
        ]),
        error(
            "`shown` is defined in the root module, which folders cannot use",
            "the files directly in the source folder are the entry of the package, and its folders cannot use them: move what is shared into a folder, for example `src/shared/`, and import that module with `use shared`"
        )
    );
}

#[test]
fn package_cannot_use_a_function_of_the_project_that_depends_on_it() {
    assert_eq!(
        errors_of(&[
            ("app/rsc.toml", APP_WITH_LABELS),
            (
                "app/src/main.rsx",
                "fn frame(text: String) -> String {\n    \"<${text}>\"\n}\n\nfn main() {\n    println(frame(\"ok\"))\n}\n"
            ),
            ("labels/rsc.toml", LABELS_TOML),
            (
                "labels/src/labels.rsx",
                "pub fn shown(text: String) -> String {\n    frame(text)\n}\n"
            ),
        ]),
        error(
            "`frame` is not defined in package `labels`",
            "the project that uses the package defines it, and a package cannot use the code of a project that depends on it"
        )
    );
}

#[test]
fn module_that_a_native_leaf_does_not_have_is_an_error() {
    assert_eq!(
        errors_of(&[
            (
                "app/rsc.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\nslugs = { path = \"../slugs\" }\n"
            ),
            (
                "app/src/main.rsx",
                &main_with("use slugs/text::{Slug}", "println(\"ok\")")
            ),
            (
                "slugs/rsc.toml",
                "[package]\nname = \"slugs\"\nversion = \"0.1.0\"\nkind = \"leaf\"\n\n[leaf]\ncapability = \"Slug\"\ncontract = \"contract.rsx\"\n"
            ),
            (
                "slugs/contract.rsx",
                "pub capability Slug {\n    fn slugify(title: String) -> String\n}\n"
            ),
        ]),
        error(
            "package `slugs` has no module `text`",
            "`slugs` is a native leaf with one contract: `use slugs` imports what the contract declares; a module of a leaf is a contract file of its own, such as `contract/text.rsx`"
        )
    );
}

#[test]
fn local_value_with_the_name_of_a_module_is_a_value() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing",
            "let shipping = 5\n    let billing = billing::total([shipping.abs()])\n    println(\"${billing.abs()}\")"
        )),
        Vec::new()
    );
}

#[test]
fn capability_of_a_function_of_another_module_is_required_from_its_caller() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                "use store\n\nfn report() -> Int {\n    match store::count() {\n        Ok(count) => count,\n        Err(_) => 0,\n    }\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
            ),
            (
                "app/src/store/invoices.rsx",
                "use std/sql::{Sql, Error}\n\npub fn count() -> Result<Int, Error> !Sql {\n    let found = Sql.query_optional<Int>(\"SELECT 1\", [])?\n    Ok(found ?? 0)\n}\n"
            ),
        ]),
        error(
            "function `report` uses capability `Sql`, which requires `!Sql` in its signature",
            "add `!Sql` to `report`'s signature or wrap the call in `mock Sql { ... } in { ... }`"
        )
    );
}

#[test]
fn capability_of_a_module_may_be_named_in_the_braces() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                "use audit::{Audit, Entry}\n\ntest \"noted\" {\n    let noted = mock Audit {\n        record(_what) => 1\n    } in {\n        audit::note(Entry { what: \"paid\" })\n    }\n    println(\"${noted}\")\n}\n"
            ),
            (
                "app/src/audit/audit.rsx",
                "pub capability Audit {\n    fn record(what: String) -> Int\n}\n\npub struct Entry {\n    pub what: String,\n}\n\npub fn note(entry: Entry) -> Int !Audit {\n    Audit.record(entry.what)\n}\n"
            ),
        ]),
        Vec::new()
    );
}

#[test]
fn use_line_of_one_file_does_not_count_for_another_file_of_the_folder() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                &main_with(
                    "use shipping",
                    "println(\"${shipping::total([1])} ${other()}\")"
                )
            ),
            (
                "app/src/other.rsx",
                "fn other() -> Int {\n    shipping::total([2])\n}\n"
            ),
            ("app/src/shipping/parcel.rsx", PARCEL),
        ]),
        error(
            "module `shipping` is not imported in this file",
            "add `use shipping` at the top of the file; `shipping::total(...)` then calls the function"
        )
    );
}

#[test]
fn help_that_repeats_an_expression_names_a_type_of_a_module_as_written() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            (
                "app/src/billing/invoice.rsx",
                "struct Invoice {\n    id: Int,\n}\n\nimpl Invoice {\n    fn count() -> Int {\n        2\n    }\n}\n\npub fn gross(price: Decimal) -> Decimal {\n    price * Invoice.count()\n}\n"
            ),
        ]),
        error(
            "type mismatch: expected `Decimal`, found `Int`",
            "`Int` and `Decimal` do not mix: `Invoice.count()` is an `Int`, convert it with `Decimal.from_int(Invoice.count())`"
        )
    );
}

#[test]
fn same_function_in_two_modules_is_fine() {
    assert_eq!(
        errors_of_main(&main_with(
            "use billing\nuse shipping",
            "println(\"${billing::total([1])} ${shipping::total([1])}\")"
        )),
        Vec::new()
    );
}

#[test]
fn same_function_twice_in_one_module_is_an_error() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            ("app/src/billing/invoice.rsx", INVOICE),
            ("app/src/billing/fees.rsx", "fn fee() -> Int {\n    2\n}\n"),
        ]),
        error(
            "function `fee` is defined twice",
            "give one of the two another name"
        )
    );
}

#[test]
fn error_inside_a_module_names_its_types_as_written() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            (
                "app/src/billing/invoice.rsx",
                "pub struct Invoice {\n    pub id: Int,\n}\n\npub fn first() -> Invoice {\n    [Invoice { id: 1 }]\n}\n"
            ),
        ])
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>(),
        ["type mismatch: expected `Invoice`, found `List<Invoice>`"]
    );
}

// --- folders ---

fn layout_error(folder_file: &str) -> Vec<String> {
    errors_of(&[
        ("app/rsc.toml", APP_WITH_LABELS),
        ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
        (folder_file, RATES),
        ("labels/rsc.toml", LABELS_TOML),
        ("labels/src/labels.rsx", LABELS),
    ])
    .into_iter()
    .map(|(message, _)| message)
    .collect()
}

#[test]
fn folder_whose_name_is_not_a_name_cannot_be_a_module() {
    assert_eq!(
        layout_error("app/src/tax-rates/rates.rsx"),
        [
            "folder `src/tax-rates` cannot be a module: `tax-rates` is not a name. A folder with `.rsx` files is a module and is called by its name (`use tax-rates`), so it is written like a function name: letters, digits and `_`, and not a keyword"
        ]
    );
}

#[test]
fn folder_named_like_a_keyword_cannot_be_a_module() {
    assert_eq!(
        layout_error("app/src/match/rates.rsx"),
        [
            "folder `src/match` cannot be a module: `match` is not a name. A folder with `.rsx` files is a module and is called by its name (`use match`), so it is written like a function name: letters, digits and `_`, and not a keyword"
        ]
    );
}

#[test]
fn folder_named_std_cannot_be_a_module() {
    assert_eq!(
        layout_error("app/src/std/rates.rsx"),
        [
            "folder `src/std` cannot be a module: `std` is the standard library (`use std/sql::{Sql}`). Give the folder another name"
        ]
    );
}

#[test]
fn folder_named_like_a_dependency_cannot_be_a_module() {
    assert_eq!(
        layout_error("app/src/labels/rates.rsx"),
        [
            "folder `src/labels` and the package `labels` under `[dependencies]` have the same name, so `use labels` could mean either. Give the folder or the dependency another name"
        ]
    );
}

const AUDIT: &str = "pub capability Audit {\n    fn record(what: String) -> Int\n}\n\ncapability Quiet {\n    fn hush(what: String) -> Int\n}\n";

fn errors_of_main_with_audit(main: &str) -> Vec<(String, String)> {
    errors_of(&[
        ("app/src/main.rsx", main),
        ("app/src/audit/audit.rsx", AUDIT),
    ])
}

#[test]
fn capability_of_another_module_without_its_use_line_shows_the_use_line() {
    assert_eq!(
        errors_of_main_with_audit(
            "fn note() -> Int !Audit {\n    Audit.record(\"x\")\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
        ),
        error(
            "capability `Audit` is not imported in this file",
            "a capability of another module is imported by name, like a type: `use audit::{Audit}`"
        )
    );
}

#[test]
fn mock_of_a_capability_of_another_module_without_its_use_line_shows_the_use_line() {
    assert_eq!(
        errors_of_main_with_audit(
            "test \"t\" {\n    mock Audit {\n        record(_what) => 1\n    } in {\n        println(\"ok\")\n    }\n}\n"
        ),
        error(
            "capability `Audit` is not imported in this file",
            "a capability of another module is imported by name, like a type: `use audit::{Audit}`"
        )
    );
}

#[test]
fn private_capability_of_another_module_without_its_use_line_says_it_is_private() {
    assert_eq!(
        errors_of_main_with_audit(
            "fn note() -> Int !Quiet {\n    Quiet.hush(\"x\")\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
        ),
        error(
            "`Quiet` is private to module `audit`",
            "only `pub` items are visible outside their folder: declare it `pub capability Quiet` in `audit`, then import it with `use audit::{Quiet}`"
        )
    );
}

#[test]
fn capability_of_the_own_folder_needs_no_use_line() {
    assert_eq!(
        errors_of(&[
            ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
            (
                "app/src/audit/audit.rsx",
                "capability Quiet {\n    fn hush(what: String) -> Int\n}\n"
            ),
            (
                "app/src/audit/use.rsx",
                "pub fn go() -> Int !Quiet {\n    Quiet.hush(\"x\")\n}\n"
            ),
        ]),
        Vec::new()
    );
}

// --- standard modules follow the rules of project modules ---

#[test]
fn second_use_line_for_a_standard_module_says_to_merge_the_two() {
    assert_eq!(
        errors_of(&[(
            "app/src/main.rsx",
            &main_with(
                "use std/sql::{Sql}\nuse std/sql::{Error}",
                "println(\"ok\")"
            )
        )]),
        error(
            "module `std/sql` is imported twice in this file",
            "a module has one `use` line per file: merge the two into `use std/sql::{Sql, Error}`"
        )
    );
}

#[test]
fn type_of_a_standard_module_is_not_known_to_a_file_that_does_not_import_it() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                &main_with("use std/http::{Request}", "println(\"ok\")")
            ),
            (
                "app/src/pages/page.rsx",
                "pub fn show(request: Request) -> Int {\n    1\n}\n"
            ),
        ]),
        error(
            "`Request` is not imported in this file",
            "a type of a standard module is imported by name: `use std/http::{Request}`"
        )
    );
}

#[test]
fn type_of_a_standard_module_without_any_use_line_shows_the_use_line() {
    assert_eq!(
        errors_of(&[(
            "app/src/main.rsx",
            "fn show(request: Request) -> Int {\n    1\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
        )]),
        error(
            "`Request` is not imported in this file",
            "a type of a standard module is imported by name: `use std/http::{Request}`"
        )
    );
}

#[test]
fn type_of_a_standard_module_missing_in_the_braces_is_added_to_the_use_line() {
    assert_eq!(
        errors_of(&[(
            "app/src/main.rsx",
            "use std/http::{Response}\n\nfn show(request: Request, response: Response) -> Int {\n    1\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
        )]),
        error(
            "`Request` is not imported in this file",
            "a type of a standard module is imported by name: `use std/http::{Response, Request}`"
        )
    );
}

#[test]
fn variant_of_a_standard_enum_is_not_known_to_a_file_that_does_not_import_it() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                &main_with("use std/http::{Method}", "println(\"ok\")")
            ),
            (
                "app/src/pages/page.rsx",
                "pub fn verb() -> Int {\n    match Method::Get {\n        Method::Get => 1,\n        _ => 2,\n    }\n}\n"
            ),
        ]),
        error(
            "`Method` is not imported in this file",
            "a type of a standard module is imported by name: `use std/http::{Method}`"
        )
    );
}

#[test]
fn capability_of_a_standard_module_is_not_known_to_a_file_that_does_not_import_it() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                &main_with("use std/sql::{Sql}", "println(\"ok\")")
            ),
            (
                "app/src/pages/page.rsx",
                "pub fn count() -> Int !Sql {\n    let _ = Sql.execute(\"DELETE FROM a\")\n    1\n}\n"
            ),
        ]),
        error(
            "capability `Sql` is not imported in this file",
            "a capability of a standard module is imported by name, like a type: `use std/sql::{Sql}`"
        )
    );
}

#[test]
fn type_of_a_standard_module_with_the_name_of_an_own_type_is_the_own_type() {
    assert_eq!(
        errors_of(&[(
            "app/src/main.rsx",
            "struct Request {\n    id: Int,\n}\n\nfn show(request: Request) -> Int {\n    request.id\n}\n\nfn main() {\n    println(\"ok\")\n}\n"
        )]),
        Vec::new()
    );
}

#[test]
fn spelling_error_in_one_file_does_not_hide_the_module_error_of_another() {
    assert_eq!(
        errors_of(&[
            (
                "app/src/main.rsx",
                "fn main() {\n    println(\"${total([1])}\")\n}\n"
            ),
            (
                "app/src/billing/invoice.rsx",
                "pub fn total(amounts: (List<Int>)) -> Int {\n    1\n}\n"
            ),
        ])
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>(),
        vec![
            "parentheses around one type are not used".to_string(),
            "`total` is not defined in this module".to_string()
        ]
    );
}

// --- a loose file follows the same rules as a file of a project ---

fn errors_of_loose_file(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

#[test]
fn type_of_a_standard_module_is_not_known_to_a_loose_file_that_does_not_import_it() {
    assert_eq!(
        errors_of_loose_file(
            "use std/http::{Response}\n\nfn f(r: Request) -> Response {\n    http::text(r.path)\n}\n\nfn main() {}\n"
        ),
        error(
            "`Request` is not imported in this file",
            "a type of a standard module is imported by name: `use std/http::{Response, Request}`"
        )
    );
}

#[test]
fn second_use_line_for_a_standard_module_in_a_loose_file_says_to_merge_the_two() {
    assert_eq!(
        errors_of_loose_file("use std/sql::{Sql}\nuse std/sql::{Error}\n\nfn main() {}\n"),
        error(
            "module `std/sql` is imported twice in this file",
            "a module has one `use` line per file: merge the two into `use std/sql::{Sql, Error}`"
        )
    );
}

fn errors_of_loose_folder(files: &[(&str, &str)]) -> Vec<String> {
    ProjectFixture::new(files)
        .check_loose("loose")
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn folder_next_to_loose_files_is_a_module() {
    assert_eq!(
        errors_of_loose_folder(&[
            (
                "loose/main.rsx",
                "use billing\n\nfn main() {\n    println(\"${billing::total([1])}\")\n}\n"
            ),
            ("loose/billing/invoice.rsx", INVOICE),
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn module_of_loose_files_is_not_known_to_a_file_that_does_not_import_it() {
    assert_eq!(
        errors_of_loose_folder(&[
            (
                "loose/main.rsx",
                "fn main() {\n    println(\"${billing::total([1])}\")\n}\n"
            ),
            ("loose/billing/invoice.rsx", INVOICE),
        ]),
        vec!["module `billing` is not imported in this file".to_string()]
    );
}

#[test]
fn function_in_the_braces_of_a_standard_module_does_not_unimport_the_names_beside_it() {
    assert_eq!(
        errors_of_loose_file(
            "use std/http::{Response, json}\n\npub fn page() -> Response {\n    http::json(1)\n}\n"
        )
        .len(),
        1
    );
}
