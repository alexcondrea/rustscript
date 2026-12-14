//! The surface of the core language is written down once, in `surface.txt`,
//! with what each entry is for. These tests keep the list and the compiler
//! equal in both directions: a keyword, node of the syntax tree, operator,
//! built-in type, method or function cannot be added without a line that says
//! what it is for, and a line cannot stay when its entry is gone. The page
//! `docs/src/language/surface.md` is generated from the same list. The tests
//! see names, the kinds of nodes of the syntax tree and the fields of those
//! nodes.
//!
//! What the list cannot see is two spellings of one entry; those and the
//! entries that do the job of another are in `surface_overlaps.txt`.

use std::{collections::BTreeSet, fs, path::PathBuf};

use rsc_conformance::check_source;
use rsc_parser::{
    AssignOp, BinOp, Block, CallArg, CapabilityDecl, ClosureParam, ConstDecl, EnumDecl, Expr,
    FieldDecl, FieldPattern, FnDecl, FnSig, HtmlAttr, HtmlChild, HtmlElement, ImplDecl,
    InterfaceDecl, InterpPart, Item, MatchArm, MockArm, Param, Pattern, Receiver, Stmt, StructDecl,
    StructInitField, TestDecl, TypeExpr, UnaryOp, UseDecl, VariantDecl, VariantKind,
    VariantPatternKind,
};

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
    Item::Const(..) => "item:const",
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
    Stmt::Let {
        pattern: _,
        ty: _,
        value: _,
        else_block: _,
        span: _,
    } => "stmt:let",
    Stmt::Var {
        name: _,
        ty: _,
        value: _,
        span: _,
    } => "stmt:var",
    Stmt::Assign {
        target: _,
        op: _,
        value: _,
        span: _,
    } => "stmt:assign",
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
    Expr::StructLit {
        path: _,
        type_args: _,
        spread: _,
        fields: _,
        span: _,
    } => "expr:struct",
    Expr::Unary {
        op: _,
        expr: _,
        span: _,
    } => "expr:unary",
    Expr::Binary {
        op: _,
        lhs: _,
        rhs: _,
        span: _,
    } => "expr:binary",
    Expr::Range {
        start: _,
        end: _,
        span: _,
    } => "expr:range",
    Expr::Field {
        base: _,
        field: _,
        optional: _,
        span: _,
    } => "expr:field",
    Expr::Index {
        base: _,
        index: _,
        span: _,
    } => "expr:index",
    Expr::Call {
        callee: _,
        type_args: _,
        args: _,
        span: _,
    } => "expr:call",
    Expr::MethodCall {
        receiver: _,
        method: _,
        optional: _,
        type_args: _,
        args: _,
        span: _,
    } => "expr:method-call",
    Expr::Try(..) => "expr:try",
    Expr::Block(..) => "expr:block",
    Expr::If {
        cond: _,
        then_branch: _,
        else_branch: _,
        span: _,
    } => "expr:if",
    Expr::For {
        binding: _,
        iter: _,
        body: _,
        span: _,
    } => "expr:for",
    Expr::Match {
        scrutinee: _,
        arms: _,
        span: _,
    } => "expr:match",
    Expr::Closure {
        params: _,
        return_type: _,
        capabilities: _,
        body: _,
        span: _,
    } => "expr:closure",
    Expr::Mock {
        capability: _,
        arms: _,
        body: _,
        span: _,
    } => "expr:mock",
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
    Pattern::List {
        elements: _,
        has_rest: _,
        span: _,
    } => "pattern:list",
    Pattern::Variant {
        path: _,
        kind: _,
        span: _,
    } => "pattern:variant",
});

node_kinds!(TYPE_FORMS, type_form_key, TypeExpr {
    TypeExpr::Unit(..) => "typeform:unit",
    TypeExpr::Named {
        name: _,
        args: _,
        span: _,
    } => "typeform:named",
    TypeExpr::Optional(..) => "typeform:optional",
    TypeExpr::Tuple(..) => "typeform:tuple",
    TypeExpr::Fn {
        params: _,
        ret: _,
        capabilities: _,
        span: _,
    } => "typeform:fn",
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
    BinOp::BitAnd => "op:&",
    BinOp::BitOr => "op:|",
    BinOp::BitXor => "op:^",
    BinOp::Shl => "op:<<",
    BinOp::Shr => "op:>>",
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
    AssignOp::BitAndAssign => "assign:&=",
    AssignOp::BitOrAssign => "assign:|=",
    AssignOp::BitXorAssign => "assign:^=",
    AssignOp::ShlAssign => "assign:<<=",
    AssignOp::ShrAssign => "assign:>>=",
});

node_kinds!(RECEIVERS, receiver_key, Receiver {
    Receiver::None => "item:fn",
    Receiver::SelfVal => "part:receiver",
    Receiver::MutSelf => "keyword:mut",
});

node_kinds!(TEXT_PARTS, text_part_key, InterpPart {
    InterpPart::Literal(..) => "expr:interpolated",
    InterpPart::Expr(..) => "expr:interpolated",
});

node_kinds!(HTML_CHILDREN, html_child_key, HtmlChild {
    HtmlChild::Text(..) => "expr:html",
    HtmlChild::Element(..) => "expr:html",
    HtmlChild::Expr(..) => "expr:html",
});

node_kinds!(VARIANT_PATTERNS, variant_pattern_key, VariantPatternKind {
    VariantPatternKind::Unit => "pattern:variant",
    VariantPatternKind::Tuple(..) => "pattern:variant",
    VariantPatternKind::Struct { fields: _ } => "pattern:variant",
});

/// The fields of a node, each with the keys of what it adds to the language.
/// A feature often arrives as a new field of an existing node (`guard` on a
/// match arm, `label` on an argument); naming every field here means that
/// such a field does not compile until someone has decided which line of the
/// inventory describes it.
macro_rules! node_parts {
    ($keys:ident, $fields_of:ident, $node:ident { $($field:ident => [$($key:literal),*],)+ }) => {
        const $keys: &[&str] = &[$($($key,)*)+];

        #[allow(dead_code)]
        fn $fields_of(node: &$node) {
            let $node { $($field: _,)+ } = node;
        }
    };
}

node_parts!(USE_PARTS, use_fields, UseDecl {
    path => [],
    symbols => [],
    span => [],
});
node_parts!(STRUCT_PARTS, struct_fields, StructDecl {
    is_pub => [],
    name => [],
    type_params => ["part:type-parameters"],
    fields => [],
    span => [],
});
node_parts!(FIELD_PARTS, field_fields, FieldDecl {
    is_pub => [],
    name => [],
    ty => [],
    default => ["part:field-default"],
    span => [],
});
node_parts!(ENUM_PARTS, enum_fields, EnumDecl {
    is_pub => [],
    name => [],
    type_params => ["part:type-parameters"],
    variants => [],
    span => [],
});
node_parts!(VARIANT_PARTS, variant_fields, VariantDecl {
    name => [],
    kind => [],
    span => [],
});
node_parts!(INTERFACE_PARTS, interface_fields, InterfaceDecl {
    is_pub => [],
    name => [],
    type_params => ["part:type-parameters"],
    methods => [],
    span => [],
});
node_parts!(IMPL_PARTS, impl_fields, ImplDecl {
    type_params => ["part:type-parameters"],
    bounds => ["part:type-bounds"],
    interface => [],
    interface_type_args => [],
    target => [],
    target_args => [],
    methods => [],
    native => [],
    module => [],
    span => [],
});
node_parts!(CAPABILITY_PARTS, capability_fields, CapabilityDecl {
    is_pub => [],
    name => [],
    methods => [],
    span => [],
});
node_parts!(CONST_PARTS, const_fields, ConstDecl {
    is_pub => [],
    name => [],
    ty => [],
    value => [],
    span => [],
});
node_parts!(PARAMETER_PARTS, parameter_fields, Param {
    name => [],
    ty => [],
    default => ["part:default-argument"],
    span => [],
});
node_parts!(SIGNATURE_PARTS, signature_fields, FnSig {
    is_pub => [],
    name => [],
    type_params => ["part:type-parameters"],
    bounds => ["part:type-bounds"],
    receiver => [],
    params => [],
    return_type => ["part:return-type"],
    capabilities => ["part:effects"],
    requires => ["part:requires"],
    span => [],
});
node_parts!(FUNCTION_PARTS, function_fields, FnDecl {
    sig => [],
    body => [],
    span => [],
});
node_parts!(TEST_PARTS, test_fields, TestDecl {
    name => [],
    body => [],
    span => [],
});
node_parts!(BLOCK_PARTS, block_fields, Block {
    stmts => [],
    tail => ["part:tail-expression"],
    span => [],
});
node_parts!(ARGUMENT_PARTS, argument_fields, CallArg {
    label => [],
    value => [],
    span => [],
});
node_parts!(STRUCT_VALUE_PARTS, struct_value_fields, StructInitField {
    name => [],
    value => [],
    span => [],
});
node_parts!(CLOSURE_PARAMETER_PARTS, closure_parameter_fields, ClosureParam {
    name => [],
    ty => [],
    span => [],
});
node_parts!(MATCH_ARM_PARTS, match_arm_fields, MatchArm {
    pattern => [],
    guard => ["part:match-guard"],
    body => [],
    span => [],
});
node_parts!(MOCK_ARM_PARTS, mock_arm_fields, MockArm {
    method => [],
    params => [],
    body => [],
    span => [],
});
node_parts!(HTML_ATTRIBUTE_PARTS, html_attribute_fields, HtmlAttr {
    name => [],
    value => [],
    span => [],
});
node_parts!(HTML_ELEMENT_PARTS, html_element_fields, HtmlElement {
    tag => [],
    attrs => [],
    children => [],
    span => [],
});
node_parts!(FIELD_PATTERN_PARTS, field_pattern_fields, FieldPattern {
    name => [],
    pattern => [],
    span => [],
});

/// What the lexer drops and no table lists. These two keys are written here
/// by hand: the test cannot notice a third kind of comment.
const COMMENTS: &[&str] = &["comment:line", "comment:block"];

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
        RECEIVERS,
        TEXT_PARTS,
        HTML_CHILDREN,
        VARIANT_PATTERNS,
        USE_PARTS,
        STRUCT_PARTS,
        FIELD_PARTS,
        ENUM_PARTS,
        VARIANT_PARTS,
        INTERFACE_PARTS,
        IMPL_PARTS,
        CAPABILITY_PARTS,
        CONST_PARTS,
        PARAMETER_PARTS,
        SIGNATURE_PARTS,
        FUNCTION_PARTS,
        TEST_PARTS,
        BLOCK_PARTS,
        ARGUMENT_PARTS,
        STRUCT_VALUE_PARTS,
        CLOSURE_PARAMETER_PARTS,
        MATCH_ARM_PARTS,
        MOCK_ARM_PARTS,
        HTML_ATTRIBUTE_PARTS,
        HTML_ELEMENT_PARTS,
        FIELD_PATTERN_PARTS,
        COMMENTS,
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
            // The job is split off from the right, so that the way an entry
            // is written may hold ` | ` itself (`a | b`).
            let parts = line
                .split_once(" | ")
                .and_then(|(key, rest)| Some((key, rest.rsplit_once(" | ")?)));
            let Some((key, (written, job))) = parts else {
                panic!("not `key | written | job`: {line}");
            };
            Some(Line::Entry(Entry { key, written, job }))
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
            // The note is split off from the right, so that the other way
            // may hold ` | ` itself (`x = x | y`).
            let parts = line.rsplit_once(" | ").and_then(|(ways, note)| {
                let mut columns = ways.splitn(4, " | ");
                Some((
                    columns.next()?,
                    columns.next()?,
                    columns.next()?,
                    columns.next()?,
                    note,
                ))
            });
            let Some((class, entry, one_way, other_way, note)) = parts else {
                panic!("not `class | entry | one way | other way | note`: {line}");
            };
            Overlap {
                class,
                entry,
                one_way,
                other_way,
                note,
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
         <!-- Generated from crates/conformance/surface.txt. Do not edit: \
         change that file and run `UPDATE_SURFACE=1 cargo test -p rsc-conformance --test surface`. -->\n\n\
         Everything a program can write without an import, with what each entry is for. \
         The list is checked against the compiler in both directions: its keywords, \
         the nodes of its syntax tree with their fields, and the built-in names it accepts. \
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
            let import = if matches!(**name, "Json") {
                "use std/json::{Json}\n"
            } else {
                ""
            };
            !check_source(&format!("{import}fn takes(value: {written}) {{\n}}\n")).is_empty()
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
