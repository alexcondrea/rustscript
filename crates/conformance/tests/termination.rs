//! Any input must end in a result or in diagnostics: no hang, no panic.

use std::sync::Mutex;

use rsc_conformance::{
    ProjectFixture, check_all, check_all_by, check_source, single_character_mutations,
    single_token_mutations,
};
use rsc_diagnostics::MODULE_SEPARATOR;

const VALID_SOURCES: [&str; 3] = [
    include_str!("../../../examples/degrees/app.rsx"),
    include_str!("../../../examples/degrees.rsx"),
    LEXER_SAMPLE,
];

/// Small on purpose: every kind of literal and nesting the lexer switches modes for.
const LEXER_SAMPLE: &str = r#"
use std/http::{Http, Response}
use std/json::{Error}
use std/text

pub struct Price { pub label: String, pub amount: Decimal = 19.99d }

// a comment with "quotes" and ${braces}
pub fn describe(price: Price, tags: List<String>) -> String {
    let note = """
        multi "line" text
        with ${price.label}
    """
    let ratio = 1.5 * 2.0
    let rounded = price.amount.round(2)
    let count = tags.len() + price.label.chars().len()
    let indexes = 0..count - 1
    for i in 0..3 {
        print("${i} of ${indexes.len()}")
    }
    "${price.label}: ${rounded} (${count}) ${note} ${ratio}"
}

pub fn Card(price: Price) -> Html {
    <div class="card" data-id=${price.label}>
        <h1>"Price"</h1>
        <span>${describe(price, ["a", "b"])}</span>
        <br />
    </div>
}

pub fn page(price: Price) -> Response {
    http::html(Card(price))
}

pub fn copy(price: Price) -> Result<Price, Error> {
    json::decode<Price>(json::encode(price))
}
"#;

/// What the parser rejects with one targeted error and then consumes itself:
/// each of these skips tokens in a loop of its own, which must end on any
/// input.
const REJECTED_CONSTRUCTS: &str = r#"
use decimal.Decimal;
use std::collections::HashMap;
use std::fmt;
use decimal::Decimal

pub fn count(items: List<Int>, n: Int) -> Int {
    var i = 0
    while i < n { i += 1 }
    while let Some(item) = items[i] { i += item }
    loop { break }
    for step in 0..=n { i += step }
    for step in 0.. { i += step }
    for step in ..n { i += step }
    for step in 0..n..2 { i += step }
    println!("{}", format!("{}", i))
    let ratio = i as f64
    i
}
"#;

/// The forms that modules add: a module in a `use` line, with and without
/// names in braces, and a path into a module in a call, as a value and as a
/// type. In a single file every one of them is an error.
const MODULE_FORMS: &str = r#"
use billing
use billing/tax::{Rate, Bracket}
use labels/render
use std/list

pub fn gross(net: Int) -> Int {
    let rate = tax::rate()
    let double = maths::double
    let invoice: billing::Invoice = billing::first()
    let doubled = for n in [1, 2] {
        maths::double(n)
    }
    net + billing::total([net]) + doubled.sum() + rate
}
"#;

/// The spellings the language has a second way for: each is one error that
/// the parser reports and reads on, so the scans for the end of a list, a
/// line or an element run on any input.
const OTHER_SPELLINGS: &str = r#"
use std/json::Json;
use std/http::{Response,}
use std/sql::{Sql}
use std/log::{Log}

struct Point { x: Int y: Int }

enum Shape { Dot Line(Int) }

capability Store

interface Named {
    pub fn name(self) -> String;
}

struct Box<T> { value: T }

impl<T> Box<T> {
    fn get(self) -> T { self.value }
}

fn apply(action: fn(Int), count: Int,) -> (Int) !Sql, Log {
    let items = [1, 2,];
    let big = 1_000;
    let padded = 007;
    let fraction = 1.50;
    let base = Point { x: 0, y: 0 };
    let both = Point { x: 1, ...base, y: 2 };
    let x = 1;
    let y = 2;
    let short = Point { x, y };
    if (count > 1) { println("\$5"); }
    var total = 0;
    for item in (items) { total += item; }
    let kind = match count { 1 => "one" 2 => "two" _ => "more" }
    let [first, ...] = items
    let value = Box { value: 1 };
    value.pick::<Int>(2)
    <br></br>
    <p class=${"card"}>"hi"</p>
    1
}
"#;

/// The contract of a native leaf: functions without a body next to types and
/// a capability. Checked as a program, each function without a body is an
/// error.
const LEAF_CONTRACT: &str = r#"
use places::{Point}

pub struct Label {
    pub text: String,
}

pub fn slugify(title: String) -> String

pub fn words<T>(title: String, limit: Int = 3) -> List<T>

pub capability Slug {
    fn unique(title: String) -> String
}

fn hidden() -> Label
"#;

/// A file of a project that uses its modules correctly.
const MODULE_USER: &str = r#"use billing::{Invoice, Status}
use billing/tax

fn label(invoice: Invoice) -> String {
    match invoice.status {
        Status::Open => "open",
        Status::Paid => "paid",
    }
}

pub fn demo() -> String {
    let invoice = billing::first()
    let billing = billing::total([invoice], tax::rate())
    let rates = for rate in [1, 2] {
        tax::scaled(rate)
    }
    "${label(invoice)} ${billing} ${rates}"
}
"#;

/// The module `billing` that `MODULE_USER` uses.
const MODULE_BILLING: &str = r#"use billing/tax
use std/list

pub enum Status {
    Open,
    Paid,
}

pub struct Invoice {
    pub amount: Int,
    pub status: Status,
}

impl Invoice {
    pub fn is_open(self) -> Bool {
        self.status == Status::Open
    }
}

pub fn first() -> Invoice {
    Invoice { amount: 10, status: Status::Open }
}

pub fn total(invoices: List<Invoice>, rate: Int) -> Int {
    let amounts = for invoice in invoices {
        if !invoice.is_open() { continue }
        invoice.amount
    }
    amounts.sum() * rate + tax::scaled(fee())
}

fn fee() -> Int {
    1
}
"#;

const MODULE_FILES: [(&str, &str); 2] = [
    ("app/src/main.rsx", MODULE_USER),
    ("app/src/billing/invoice.rsx", MODULE_BILLING),
];

fn project_with_modules() -> ProjectFixture {
    ProjectFixture::new(&[
        MODULE_FILES[0],
        MODULE_FILES[1],
        (
            "app/src/billing/tax/rates.rsx",
            "pub fn rate() -> Int {\n    2\n}\n\npub fn scaled(n: Int) -> Int {\n    n * rate()\n}\n",
        ),
    ])
}

#[test]
fn sources_are_valid_before_they_are_mutated() {
    for source in VALID_SOURCES {
        assert_eq!(check_source(source), vec![]);
    }
}

#[test]
fn mock_arm_with_a_wrong_arrow_is_rejected() {
    let source = r#"
test "t" {
    mock Sql {
        query(sql, params) < {
            Ok(1)
        }
    } in {
        assert(true)
    }
}
"#;

    let rejected = check_all(std::iter::once(source.to_string()));

    assert_eq!(rejected, 1);
}

#[test]
fn check_ends_for_every_single_token_mutation_of_the_valid_sources() {
    let rejected = check_all(VALID_SOURCES.into_iter().flat_map(single_token_mutations));

    assert!(rejected > 0);
}

#[test]
fn check_ends_for_every_single_character_mutation_of_the_lexer_sample() {
    let rejected = check_all(single_character_mutations(LEXER_SAMPLE));

    assert!(rejected > 0);
}

#[test]
fn check_ends_for_every_single_token_mutation_of_the_rejected_constructs() {
    let mutations: Vec<String> = single_token_mutations(REJECTED_CONSTRUCTS).collect();

    let rejected = check_all(mutations.iter().cloned());

    assert_eq!(rejected, mutations.len());
}

#[test]
fn check_ends_for_every_single_character_mutation_of_the_rejected_constructs() {
    let rejected = check_all(single_character_mutations(REJECTED_CONSTRUCTS));

    assert!(rejected > 0);
}

#[test]
fn check_ends_for_every_single_token_mutation_of_the_module_forms() {
    let mutations: Vec<String> = single_token_mutations(MODULE_FORMS).collect();

    let rejected = check_all(mutations.iter().cloned());

    assert_eq!(rejected, mutations.len());
}

#[test]
fn check_ends_for_every_single_character_mutation_of_the_module_forms() {
    let rejected = check_all(single_character_mutations(MODULE_FORMS));

    assert!(rejected > 0);
}

#[test]
fn check_ends_for_every_single_token_mutation_of_a_leaf_contract() {
    let mutations: Vec<String> = single_token_mutations(LEAF_CONTRACT).collect();

    let rejected = check_all(mutations.iter().cloned());

    assert_eq!(rejected, mutations.len());
}

#[test]
fn check_ends_for_every_single_character_mutation_of_a_leaf_contract() {
    let rejected = check_all(single_character_mutations(LEAF_CONTRACT));

    assert!(rejected > 0);
}

#[test]
fn project_with_modules_is_valid_before_it_is_mutated() {
    assert_eq!(project_with_modules().check(), vec![]);
}

#[test]
fn check_of_a_project_ends_for_every_single_token_mutation_of_its_files() {
    let project = project_with_modules();

    let rejected: usize = MODULE_FILES
        .iter()
        .map(|(path, source)| {
            let rejected = check_all_by(single_token_mutations(source), |mutated| {
                project.write(path, mutated);
                project.check()
            });
            project.write(path, source);
            rejected
        })
        .sum();

    assert!(rejected > 0);
}

#[test]
fn no_diagnostic_for_a_mutated_file_of_a_project_shows_an_internal_name() {
    let project = project_with_modules();
    let leaks = Mutex::new(Vec::new());

    for (path, source) in MODULE_FILES {
        check_all_by(single_token_mutations(source), |mutated| {
            project.write(path, mutated);
            let rendered = project.rendered();
            if rendered.contains(MODULE_SEPARATOR) {
                leaks.lock().unwrap().push(rendered);
            }
            project.check()
        });
        project.write(path, source);
    }

    assert_eq!(leaks.into_inner().unwrap(), Vec::<String>::new());
}

/// A project that uses a native leaf: the root contract with a type, plain
/// functions and a capability, and a program that uses all of them.
const LEAF_ROOT_CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub struct Stats {
    pub words: Int,
}

pub fn shout(text: String) -> String

pub fn stats(text: String, limit: Int = 3) -> Result<Stats, Error>

pub capability Clipboard {
    fn copy(text: String) -> Int
}
"#;

const LEAF_USER: &str = r#"use text::{Stats, Clipboard, Error}
use text/words::{Word}
use std/list

fn count(input: String) -> Result<Stats, Error> {
    text::stats(input)
}

fn paste(input: String) -> Int !Clipboard {
    Clipboard.copy(text::shout(input))
}

pub fn demo() -> String {
    let found: List<Word> = words::split("a bb")
    let shouts = for word in ["a"] {
        text::shout(word)
    }
    "${found.len()} ${shouts.join("")}"
}

test "the capability is replaced" {
    let copied = mock Clipboard {
        copy(text) => text.len()
    } in {
        paste("abc")
    }
    assert_eq(copied, 3)
}
"#;

const LEAF_FILES: [(&str, &str); 2] = [
    ("app/src/main.rsx", LEAF_USER),
    ("text/contract.rsx", LEAF_ROOT_CONTRACT),
];

fn project_with_a_leaf() -> ProjectFixture {
    ProjectFixture::new(&[
        (
            "app/rsc.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ntext = { path = \"../text\" }\n",
        ),
        LEAF_FILES[0],
        (
            "text/rsc.toml",
            "[package]\nname = \"text\"\nversion = \"0.1.0\"\nkind = \"leaf\"\n",
        ),
        LEAF_FILES[1],
        (
            "text/contract/words.rsx",
            "pub struct Word {\n    pub text: String,\n}\n\npub fn split(text: String) -> List<Word>\n",
        ),
    ])
}

#[test]
fn project_with_a_leaf_is_valid_before_it_is_mutated() {
    assert_eq!(project_with_a_leaf().check(), vec![]);
}

#[test]
fn check_ends_for_every_single_token_mutation_of_a_leaf_contract_and_its_user() {
    let project = project_with_a_leaf();
    let leaks = Mutex::new(Vec::new());

    let rejected: usize = LEAF_FILES
        .iter()
        .map(|(path, source)| {
            let rejected = check_all_by(single_token_mutations(source), |mutated| {
                project.write(path, mutated);
                let rendered = project.rendered();
                if rendered.contains(MODULE_SEPARATOR) {
                    leaks.lock().unwrap().push(rendered);
                }
                project.check()
            });
            project.write(path, source);
            rejected
        })
        .sum();

    assert_eq!(
        (rejected > 0, leaks.into_inner().unwrap()),
        (true, Vec::<String>::new())
    );
}

#[test]
fn check_ends_for_every_single_token_mutation_of_the_other_spellings() {
    let mutations: Vec<String> = single_token_mutations(OTHER_SPELLINGS).collect();

    let rejected = check_all(mutations.iter().cloned());

    assert_eq!(rejected, mutations.len());
}

#[test]
fn check_ends_for_every_single_character_mutation_of_the_other_spellings() {
    let rejected = check_all(single_character_mutations(OTHER_SPELLINGS));

    assert!(rejected > 0);
}

#[test]
fn every_other_spelling_is_reported_and_none_hides_the_next() {
    let diagnostics = check_source(OTHER_SPELLINGS);

    let spelling = diagnostics.iter().filter(|d| d.phase == "spelling").count();

    assert_eq!(spelling, 40);
}
