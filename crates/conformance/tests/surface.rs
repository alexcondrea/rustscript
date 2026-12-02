//! The surface of the core language is written down once, in `surface.txt`,
//! with what each entry is for. These tests keep the list and the compiler
//! equal in both directions: a keyword, node of the syntax tree, operator,
//! built-in type, method or function cannot be added without a line that says
//! what it is for, and a line cannot stay when its entry is gone. The page
//! `docs/src/language/surface.md` is generated from the same list.
//!
//! What the list cannot see is two spellings of one entry; those and the
//! entries that do the job of another are in `surface_overlaps.txt`.

use std::{collections::BTreeSet, fs, path::PathBuf};

use rsc_conformance::check_source;
use rsc_parser::{AssignOp, BinOp, Expr, Item, Pattern, Stmt, TypeExpr, UnaryOp, VariantKind};

const INVENTORY: &str = include_str!("../surface.txt");
const OVERLAPS: &str = include_str!("../surface_overlaps.txt");

/// One key per variant. The function is never called: it exists so that a new
/// variant does not compile until it has a key, and the keys become a list.
macro_rules! node_kinds {
    ($keys:ident, $key_of:ident, $node:ty { $($variant:pat => $key:literal,)+ }) => {
        const $keys: &[&str] = &[$($key,)+];

        #[allow(dead_code)]
        fn $key_of(node: &$node) -> &'static str {
            match node {
                $($variant => $key,)+
            }
        }
    };
}

node_kinds!(ITEMS, item_key, Item {
    Item::Use(..) => "item:use",
    Item::Struct(..) => "item:struct",
    Item::Enum(..) => "item:enum",
    Item::Interface(..) => "item:interface",
    Item::Impl(..) => "item:impl",
    Item::Capability(..) => "item:capability",
    Item::Fn(..) => "item:fn",
    Item::FnSig(..) => "item:fn-declaration",
    Item::Test(..) => "item:test",
});

node_kinds!(VARIANTS, variant_key, VariantKind {
    VariantKind::Unit => "variant:unit",
    VariantKind::Tuple(..) => "variant:tuple",
    VariantKind::Struct(..) => "variant:struct",
});

node_kinds!(STATEMENTS, statement_key, Stmt {
    Stmt::Let { .. } => "stmt:let",
    Stmt::Var { .. } => "stmt:var",
    Stmt::Assign { .. } => "stmt:assign",
    Stmt::Expr(..) => "stmt:expr",
});

node_kinds!(EXPRESSIONS, expression_key, Expr {
    Expr::Unit(..) => "expr:unit",
    Expr::Int(..) => "expr:int",
    Expr::Float(..) => "expr:float",
    Expr::Decimal(..) => "expr:decimal",
    Expr::Bool(..) => "expr:bool",
    Expr::String(..) => "expr:string",
    Expr::Interpolated(..) => "expr:interpolated",
    Expr::SelfVal(..) => "expr:self",
    Expr::Ident(..) => "expr:ident",
    Expr::Path(..) => "expr:path",
    Expr::Tuple(..) => "expr:tuple",
    Expr::List(..) => "expr:list",
    Expr::Map(..) => "expr:map",
    Expr::StructLit { .. } => "expr:struct",
    Expr::Unary { .. } => "expr:unary",
    Expr::Binary { .. } => "expr:binary",
    Expr::Range { .. } => "expr:range",
    Expr::Field { .. } => "expr:field",
    Expr::Index { .. } => "expr:index",
    Expr::Call { .. } => "expr:call",
    Expr::MethodCall { .. } => "expr:method-call",
    Expr::Try(..) => "expr:try",
    Expr::Block(..) => "expr:block",
    Expr::If { .. } => "expr:if",
    Expr::For { .. } => "expr:for",
    Expr::Match { .. } => "expr:match",
    Expr::Closure { .. } => "expr:closure",
    Expr::Mock { .. } => "expr:mock",
    Expr::Html(..) => "expr:html",
    Expr::Return(..) => "expr:return",
    Expr::Break(..) => "expr:break",
    Expr::Continue(..) => "expr:continue",
});

node_kinds!(PATTERNS, pattern_key, Pattern {
    Pattern::Wildcard(..) => "pattern:wildcard",
    Pattern::Ident(..) => "pattern:ident",
    Pattern::Literal(..) => "pattern:literal",
    Pattern::Tuple(..) => "pattern:tuple",
    Pattern::List { .. } => "pattern:list",
    Pattern::Variant { .. } => "pattern:variant",
});

node_kinds!(TYPE_FORMS, type_form_key, TypeExpr {
    TypeExpr::Unit(..) => "typeform:unit",
    TypeExpr::Named { .. } => "typeform:named",
    TypeExpr::Optional(..) => "typeform:optional",
    TypeExpr::Tuple(..) => "typeform:tuple",
    TypeExpr::Fn { .. } => "typeform:fn",
});

node_kinds!(BINARY_OPERATORS, binary_operator_key, BinOp {
    BinOp::Add => "op:+",
    BinOp::Sub => "op:-",
    BinOp::Mul => "op:*",
    BinOp::Div => "op:/",
    BinOp::Rem => "op:%",
    BinOp::Eq => "op:==",
    BinOp::NotEq => "op:!=",
    BinOp::Lt => "op:<",
    BinOp::LtEq => "op:<=",
    BinOp::Gt => "op:>",
    BinOp::GtEq => "op:>=",
    BinOp::And => "op:&&",
    BinOp::Or => "op:||",
    BinOp::NullCoalesce => "op:??",
});

node_kinds!(UNARY_OPERATORS, unary_operator_key, UnaryOp {
    UnaryOp::Neg => "unary:-",
    UnaryOp::Not => "unary:!",
});

node_kinds!(ASSIGNMENTS, assignment_key, AssignOp {
    AssignOp::Assign => "assign:=",
    AssignOp::AddAssign => "assign:+=",
    AssignOp::SubAssign => "assign:-=",
    AssignOp::MulAssign => "assign:*=",
    AssignOp::DivAssign => "assign:/=",
});

/// Everything the compiler has, as inventory keys.
fn keys_of_the_compiler() -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for kinds in [
        ITEMS,
        VARIANTS,
        STATEMENTS,
        EXPRESSIONS,
        PATTERNS,
        TYPE_FORMS,
        BINARY_OPERATORS,
        UNARY_OPERATORS,
        ASSIGNMENTS,
    ] {
        keys.extend(kinds.iter().map(|key| key.to_string()));
    }
    for (keyword, _) in rsc_lexer::KEYWORDS {
        keys.insert(format!("keyword:{keyword}"));
    }
    let surface = rsc_typeck::builtin_surface();
    for name in surface.type_names {
        keys.insert(format!("type:{name}"));
    }
    for (type_name, methods) in &surface.methods {
        for method in *methods {
            keys.insert(format!("method:{type_name}.{method}"));
        }
    }
    for method in surface.universal_methods {
        keys.insert(format!("method:*.{method}"));
    }
    for (type_name, methods) in surface.static_methods {
        for method in *methods {
            keys.insert(format!("static:{type_name}.{method}"));
        }
    }
    for name in surface.functions {
        keys.insert(format!("fn:{name}"));
    }
    for name in surface.constructors {
        keys.insert(format!("ctor:{name}"));
    }
    for name in surface.values {
        keys.insert(format!("value:{name}"));
    }
    keys
}

struct Entry {
    key: &'static str,
    written: &'static str,
    job: &'static str,
}

enum Line {
    Section(&'static str),
    Entry(Entry),
}

/// The lines of the inventory: `# ---- title ----` starts a section, any
/// other `#` line is a comment, the rest is `key | written | job`.
fn inventory() -> Vec<Line> {
    INVENTORY
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if let Some(title) = line
                .strip_prefix("# ---- ")
                .and_then(|rest| rest.strip_suffix(" ----"))
            {
                return Some(Line::Section(title));
            }
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let parts: Vec<&str> = line.splitn(3, " | ").collect();
            assert_eq!(parts.len(), 3, "not `key | written | job`: {line}");
            Some(Line::Entry(Entry {
                key: parts[0],
                written: parts[1],
                job: parts[2],
            }))
        })
        .collect()
}

fn entries() -> Vec<Entry> {
    inventory()
        .into_iter()
        .filter_map(|line| match line {
            Line::Entry(entry) => Some(entry),
            Line::Section(_) => None,
        })
        .collect()
}

struct Overlap {
    class: &'static str,
    entry: &'static str,
    one_way: &'static str,
    other_way: &'static str,
    note: &'static str,
}

/// `class | entry key | one way | the other way | note`
fn overlaps() -> Vec<Overlap> {
    OVERLAPS
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let parts: Vec<&str> = line.splitn(5, " | ").collect();
            assert_eq!(
                parts.len(),
                5,
                "not `class | entry | one way | other way | note`: {line}"
            );
            Overlap {
                class: parts[0],
                entry: parts[1],
                one_way: parts[2],
                other_way: parts[3],
                note: parts[4],
            }
        })
        .collect()
}

const OVERLAP_CLASSES: &[(&str, &str)] = &[
    ("synonym", "Two spellings of exactly the same thing"),
    ("no effect", "Accepted and ignored"),
    (
        "shorthand",
        "A short form of one case of a more general form",
    ),
    (
        "two mechanisms",
        "Two general features that can each do the job",
    ),
];

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

fn page() -> String {
    let mut page = String::from(
        "# The Language Surface\n\n\
         <!-- Generated from crates/conformance/surface.txt and surface_overlaps.txt. Do not edit: \
         change those files and run `UPDATE_SURFACE=1 cargo test -p rsc-conformance --test surface`. -->\n\n\
         Everything a program can write without an import, with what each entry is for. \
         The list is checked against the compiler in both directions, so it is complete: \
         a name or a form that is not here is not part of the core language. \
         Standard modules, leafs and capabilities are described on their own pages.\n",
    );
    for line in inventory() {
        match line {
            Line::Section(title) => {
                let mut title = title.to_string();
                if let Some(first) = title.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                page.push_str(&format!(
                    "\n## {title}\n\n| Written | What it is for |\n| :--- | :--- |\n"
                ));
            }
            Line::Entry(entry) => {
                page.push_str(&format!(
                    "| {} | {} |\n",
                    cell(entry.written),
                    cell(entry.job)
                ));
            }
        }
    }

    let overlaps = overlaps();
    page.push_str(
        "\n## Overlaps\n\n\
         RustScript aims at one way to do a thing. These are the places where there are two today: \
         an entry above whose job another form also does, or one entry with two spellings. \
         Each is listed until it is removed or kept on purpose.\n",
    );
    for (class, title) in OVERLAP_CLASSES {
        let of_class: Vec<&Overlap> = overlaps.iter().filter(|o| o.class == *class).collect();
        if of_class.is_empty() {
            continue;
        }
        page.push_str(&format!(
            "\n### {title}\n\n| One way | The other way | Note |\n| :--- | :--- | :--- |\n"
        ));
        for overlap in of_class {
            page.push_str(&format!(
                "| {} | {} | {} |\n",
                cell(overlap.one_way),
                cell(overlap.other_way),
                cell(overlap.note)
            ));
        }
    }
    page
}

fn page_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/src/language/surface.md")
}

#[test]
fn every_entry_of_the_compiler_has_a_line_in_the_inventory() {
    let listed: BTreeSet<String> = entries().iter().map(|e| e.key.to_string()).collect();
    let missing: Vec<String> = keys_of_the_compiler()
        .difference(&listed)
        .cloned()
        .collect();
    assert_eq!(
        missing,
        Vec::<String>::new(),
        "add a line to crates/conformance/surface.txt that says what each of these is for, \
         and check surface_overlaps.txt: does another form already do that job?"
    );
}

#[test]
fn every_line_of_the_inventory_is_an_entry_of_the_compiler() {
    let compiler = keys_of_the_compiler();
    let stale: Vec<&str> = entries()
        .iter()
        .map(|entry| entry.key)
        .filter(|key| !compiler.contains(*key))
        .collect();
    assert_eq!(stale, Vec::<&str>::new());
}

#[test]
fn no_entry_is_listed_twice() {
    let mut seen = BTreeSet::new();
    let twice: Vec<&str> = entries()
        .iter()
        .map(|entry| entry.key)
        .filter(|key| !seen.insert(*key))
        .collect();
    assert_eq!(twice, Vec::<&str>::new());
}

#[test]
fn every_entry_says_how_it_is_written_and_what_it_is_for() {
    let incomplete: Vec<&str> = entries()
        .iter()
        .filter(|entry| !entry.written.contains('`') || entry.job.trim().is_empty())
        .map(|entry| entry.key)
        .collect();
    assert_eq!(incomplete, Vec::<&str>::new());
}

#[test]
fn every_overlap_names_an_entry_and_a_known_class() {
    let listed: BTreeSet<&str> = entries().iter().map(|entry| entry.key).collect();
    let wrong: Vec<String> = overlaps()
        .iter()
        .filter(|overlap| {
            !listed.contains(overlap.entry)
                || !OVERLAP_CLASSES
                    .iter()
                    .any(|(class, _)| *class == overlap.class)
                || overlap.one_way.trim().is_empty()
                || overlap.other_way.trim().is_empty()
                || overlap.note.trim().is_empty()
        })
        .map(|overlap| format!("{} | {}", overlap.class, overlap.entry))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn every_built_in_type_name_is_accepted_as_a_type() {
    let rejected: Vec<String> = rsc_typeck::builtin_surface()
        .type_names
        .iter()
        .filter(|name| {
            let written = match **name {
                "List" => "List<Int>".to_string(),
                "Map" => "Map<String, Int>".to_string(),
                "Result" => "Result<Int, String>".to_string(),
                other => other.to_string(),
            };
            !check_source(&format!("fn takes(value: {written}) {{\n}}\n")).is_empty()
        })
        .map(|name| name.to_string())
        .collect();
    assert_eq!(rejected, Vec::<String>::new());
}

#[test]
fn page_of_the_surface_is_the_one_generated_from_the_inventory() {
    let generated = page();
    if std::env::var_os("UPDATE_SURFACE").is_some() {
        fs::write(page_path(), &generated).unwrap();
    }
    let committed = fs::read_to_string(page_path()).unwrap_or_default();
    assert!(
        committed == generated,
        "docs/src/language/surface.md is not what the inventory generates: \
         run `UPDATE_SURFACE=1 cargo test -p rsc-conformance --test surface`"
    );
}
