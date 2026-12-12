//! Bidirectional typechecker, exhaustiveness verifier, and `!Capability` checker for RustScript.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod requires;

use rsc_diagnostics::{
    Diagnostic, JSON_FUNCTIONS, JSON_PATCH, MODULE_SEPARATOR, REPORTED_EXPR, Span, is_json_patch,
};
use rsc_parser::ast::*;
use rsc_parser::rust_names::rustscript_type_for;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Unit,
    Bool,
    Int,
    Float,
    Decimal,
    BigInt,
    String,
    Bytes,
    DateTime,
    Date,
    Duration,
    Zone,
    Html,
    Json,
    SqlParam,
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    Tuple(Vec<Ty>),
    Struct {
        name: String,
        args: Vec<Ty>,
    },
    Enum {
        name: String,
        args: Vec<Ty>,
    },
    Interface {
        name: String,
        args: Vec<Ty>,
    },
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
        caps: BTreeSet<String>,
    },
    Param(String),
    Dynamic,
    Var(u32),
    Never,
    Error,
}

impl Ty {
    pub fn display(&self) -> String {
        match self {
            Ty::Unit => "()".into(),
            Ty::Bool => "Bool".into(),
            Ty::Int => "Int".into(),
            Ty::Float => "Float".into(),
            Ty::Decimal => "Decimal".into(),
            Ty::BigInt => "BigInt".into(),
            Ty::String => "String".into(),
            Ty::Bytes => "Bytes".into(),
            Ty::DateTime => "DateTime".into(),
            Ty::Date => "Date".into(),
            Ty::Duration => "Duration".into(),
            Ty::Zone => "Zone".into(),
            Ty::Html => "Html".into(),
            Ty::Json => "Json".into(),
            Ty::SqlParam => "SqlParam".into(),
            Ty::List(t) => format!("List<{}>", t.display()),
            Ty::Map(k, v) => format!("Map<{}, {}>", k.display(), v.display()),
            Ty::Option(t) => format!("{}?", t.display()),
            Ty::Result(ok, err) => format!("Result<{}, {}>", ok.display(), err.display()),
            Ty::Tuple(ts) => {
                let inner: Vec<_> = ts.iter().map(|t| t.display()).collect();
                format!("({})", inner.join(", "))
            }
            Ty::Struct { name, args } | Ty::Enum { name, args } | Ty::Interface { name, args } => {
                let name = rsc_diagnostics::display_name(name);
                if args.is_empty() {
                    name.to_string()
                } else {
                    let inner: Vec<_> = args.iter().map(|t| t.display()).collect();
                    format!("{name}<{}>", inner.join(", "))
                }
            }
            Ty::Fn { params, ret, caps } => {
                let ps: Vec<_> = params.iter().map(|t| t.display()).collect();
                let cap_str = if caps.is_empty() {
                    String::new()
                } else {
                    let cs: Vec<_> = caps.iter().map(|cap| format!("!{cap}")).collect();
                    format!(" {}", cs.join(", "))
                };
                format!("fn({}) -> {}{}", ps.join(", "), ret.display(), cap_str)
            }
            Ty::Param(name) => name.clone(),
            Ty::Dynamic => "any".into(),
            Ty::Var(id) => format!("?T{id}"),
            Ty::Never => "!".into(),
            Ty::Error => "<error>".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub name: String,
    /// Declared `pub`: a field without it is used only inside its module.
    /// A field of an enum variant has no privacy and counts as `pub`.
    pub is_pub: bool,
    pub ty: Ty,
    pub has_default: bool,
    pub default_expr: Option<Expr>,
}

#[derive(Debug, Clone)]
pub enum VariantInfo {
    Unit,
    Tuple(Vec<Ty>),
    Struct(Vec<FieldInfo>),
}

#[derive(Debug, Clone)]
pub struct StructInfo {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone)]
pub struct EnumInfo {
    pub name: String,
    pub type_params: Vec<String>,
    pub variants: BTreeMap<String, VariantInfo>,
    pub variant_order: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParamInfo {
    pub name: String,
    pub ty: Ty,
    pub has_default: bool,
    pub default_expr: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct FnInfo {
    pub name: String,
    pub type_params: Vec<String>,
    pub receiver: Receiver,
    pub params: Vec<ParamInfo>,
    pub ret: Ty,
    pub caps: BTreeSet<String>,
    pub requires: Vec<Requirement>,
    /// The names the conditions of `requires` read the parameters by, in the
    /// order of `params`: the interface names them for a method that
    /// implements it.
    pub requires_names: Vec<String>,
    /// What each type parameter must support, the `impl`'s bounds first.
    pub bounds: Vec<(String, Bound)>,
}

#[derive(Debug, Clone)]
pub struct InterfaceInfo {
    pub name: String,
    pub type_params: Vec<String>,
    pub methods: BTreeMap<String, FnInfo>,
}

/// A bound that a call puts on the type it gave a generic parameter.
/// Why values of a type cannot be compared with `==`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Incomparable {
    Function,
    Interface(String),
}

/// Where a generic function gets the types of its bounded parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoundSite {
    Call,
    MethodCall,
    /// The function is used as a value, as in `apply(lt)`.
    Value,
}

struct PendingBound {
    callee: String,
    site: BoundSite,
    param: String,
    bound: Bound,
    ty: Ty,
    span: Span,
    scope: Option<HashMap<String, Bound>>,
}

/// A `const`: its declared type and the value it stands for.
#[derive(Debug, Clone)]
pub struct ConstInfo {
    pub ty: Ty,
    pub value: Expr,
    pub is_pub: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TypeEnv {
    pub consts: HashMap<String, ConstInfo>,
    pub structs: HashMap<String, StructInfo>,
    pub enums: HashMap<String, EnumInfo>,
    pub interfaces: HashMap<String, InterfaceInfo>,
    pub interface_impls: BTreeSet<(String, String)>,
    pub capabilities: HashMap<String, HashMap<String, FnInfo>>,
    pub functions: HashMap<String, FnInfo>,
    pub methods: HashMap<(String, String), FnInfo>,
    /// Tracks span start of every `for` expression whose body evaluates to a `List<U>` (as opposed to `()`).
    pub list_for_spans: BTreeSet<Span>,
    /// Spans of `expr?.field` or `expr?.method()` where `expr` is `Result<T, E>` (meaning `(expr?).field`).
    pub try_chain_spans: BTreeSet<Span>,
    /// Spans of direct value arguments to `concurrent(e1, e2)` that should be auto-wrapped into 0-arg thunks.
    pub concurrent_thunk_spans: BTreeSet<Span>,
    /// The methods that modules add to built-in types, by the name of the
    /// type (`String`, `List`) and the method.
    pub extensions: HashMap<(String, String), Vec<ExtensionInfo>>,
    /// The calls of an extension method that has a body, by the span of the
    /// call, so that lowering can call the function directly.
    pub extension_calls: BTreeMap<Span, ExtensionCall>,
    /// The calls of a native extension method that has `requires` lines, by
    /// the span of the call: the native code has no body to check them in, so
    /// lowering checks them before the call.
    pub guarded_native_calls: BTreeMap<Span, ExtensionCall>,
    /// The spans of the `items[i]` and `map[k]` that stand on the way to what
    /// an assignment or a `mut self` call changes: they are the element
    /// itself, and a missing one is a run-time error.
    pub place_index_spans: BTreeSet<Span>,
    /// The parameters of a user method called with fewer arguments than it
    /// has, by the span of the call: the method is found by name at run
    /// time, so lowering fills the defaults from these.
    pub method_defaults: BTreeMap<Span, Vec<ParamInfo>>,
    /// The type arguments of each call of a generic capability method and
    /// of `json::decode`, by the span of the call, in the order of the type
    /// parameters: written or inferred, resolved once the types of the whole
    /// function are known. The leaf decodes into them at run time.
    pub call_type_args: BTreeMap<Span, Vec<Ty>>,
    /// The input type of each `fuzz` call, `Bytes` or `String`, by the span
    /// of the name `fuzz`: the VM changes inputs of that type.
    pub fuzz_inputs: BTreeMap<Span, Ty>,
}

/// A method that a module adds to a built-in type.
#[derive(Debug, Clone)]
pub struct ExtensionInfo {
    /// The module that declares it, as a `use` line writes it.
    pub module: String,
    pub is_pub: bool,
    /// Declared without a body: the VM provides it.
    pub is_native: bool,
    /// How many type parameters the `impl` declares: the first type
    /// parameters of `info`.
    pub impl_arity: usize,
    /// The type arguments of the receiver the method is for, written with
    /// the type parameters of the `impl` (`impl<T> List` has `T`,
    /// `impl List<Int>` has `Int`); empty for a type without arguments.
    pub target: Vec<Ty>,
    /// What the lowering files the method under, see [`extension_owner`].
    pub owner: String,
    pub info: FnInfo,
}

/// A call of an extension method that has a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionCall {
    pub module: String,
    pub type_name: String,
    pub method: String,
    pub owner: String,
}

/// The modules a file may use extension methods of: its own module, and
/// every module it has a `use` line for.
#[derive(Debug, Clone, Default)]
pub struct FileExtensions {
    pub own: String,
    pub imported: BTreeSet<String>,
}

/// Which extension methods each file can use.
#[derive(Debug, Clone, Default)]
pub struct ExtensionScopes {
    pub files: HashMap<u32, FileExtensions>,
    /// The methods of the standard modules, as `(module, type, method)`, for
    /// the help that says which module to import.
    pub standard_methods: Vec<(String, String, String)>,
}

/// The built-in types that modules can add methods to, with the number of
/// type arguments each has.
const EXTENDABLE_TYPES: &[(&str, usize)] = &[
    ("BigInt", 0),
    ("Bool", 0),
    ("Bytes", 0),
    ("Date", 0),
    ("DateTime", 0),
    ("Decimal", 0),
    ("Duration", 0),
    ("Float", 0),
    ("Html", 0),
    ("Int", 0),
    ("List", 1),
    ("Map", 2),
    ("String", 0),
];

/// The name under which extension methods of `ty` are kept.
pub fn extendable_type_name(ty: &Ty) -> Option<&'static str> {
    Some(match ty {
        Ty::BigInt => "BigInt",
        Ty::Bool => "Bool",
        Ty::Bytes => "Bytes",
        Ty::Date => "Date",
        Ty::DateTime => "DateTime",
        Ty::Decimal => "Decimal",
        Ty::Duration => "Duration",
        Ty::Float => "Float",
        Ty::Html => "Html",
        Ty::Int => "Int",
        Ty::List(_) => "List",
        Ty::Map(_, _) => "Map",
        Ty::String => "String",
        _ => return None,
    })
}

/// An upper-case name as a binding is written: `STEP` as `step`, `Total`
/// as `total`.
fn lower_case_name(name: &str) -> String {
    if name.chars().all(|c| !c.is_lowercase()) {
        name.to_lowercase()
    } else {
        let mut chars = name.chars();
        chars.next().map_or(String::new(), |first| {
            first.to_lowercase().chain(chars).collect()
        })
    }
}

/// Whether `expr` names a place a change can be written back to: a name,
/// `self`, or a field or element of one.
fn is_place(expr: &Expr) -> bool {
    match expr {
        Expr::Ident(..) | Expr::SelfVal(_) => true,
        Expr::Field { base, .. } | Expr::Index { base, .. } => is_place(base),
        _ => false,
    }
}

/// `ty` with the type parameters in `mapping` replaced by their arguments.
fn with_type_args(ty: &Ty, mapping: &HashMap<String, Ty>) -> Ty {
    let each =
        |parts: &[Ty]| -> Vec<Ty> { parts.iter().map(|t| with_type_args(t, mapping)).collect() };
    match ty {
        Ty::Param(name) => mapping.get(name).cloned().unwrap_or_else(|| ty.clone()),
        Ty::List(inner) => Ty::List(Box::new(with_type_args(inner, mapping))),
        Ty::Option(inner) => Ty::Option(Box::new(with_type_args(inner, mapping))),
        Ty::Map(a, b) => Ty::Map(
            Box::new(with_type_args(a, mapping)),
            Box::new(with_type_args(b, mapping)),
        ),
        Ty::Result(a, b) => Ty::Result(
            Box::new(with_type_args(a, mapping)),
            Box::new(with_type_args(b, mapping)),
        ),
        Ty::Tuple(parts) => Ty::Tuple(each(parts)),
        Ty::Struct { name, args } => Ty::Struct {
            name: name.clone(),
            args: each(args),
        },
        Ty::Enum { name, args } => Ty::Enum {
            name: name.clone(),
            args: each(args),
        },
        Ty::Interface { name, args } => Ty::Interface {
            name: name.clone(),
            args: each(args),
        },
        _ => ty.clone(),
    }
}

/// Whether `name` is a built-in type that modules can add methods to.
pub fn is_extendable_type(name: &str) -> bool {
    EXTENDABLE_TYPES.iter().any(|(known, _)| *known == name)
}

fn extendable_self_type(name: &str, args: &[Ty]) -> Option<Ty> {
    let arg = |index: usize| args.get(index).cloned().unwrap_or(Ty::Error);
    Some(match name {
        "BigInt" => Ty::BigInt,
        "Bool" => Ty::Bool,
        "Bytes" => Ty::Bytes,
        "Date" => Ty::Date,
        "DateTime" => Ty::DateTime,
        "Decimal" => Ty::Decimal,
        "Duration" => Ty::Duration,
        "Float" => Ty::Float,
        "Html" => Ty::Html,
        "Int" => Ty::Int,
        "List" => Ty::List(Box::new(arg(0))),
        "Map" => Ty::Map(Box::new(arg(0)), Box::new(arg(1))),
        "String" => Ty::String,
        _ => return None,
    })
}

/// A built-in type with the type arguments an `impl` is for, as a message
/// writes it (`List<Int>`).
fn target_text(type_name: &str, target: &[Ty]) -> String {
    if target.is_empty() {
        type_name.to_string()
    } else {
        let args: Vec<String> = target.iter().map(Ty::display).collect();
        format!("{type_name}<{}>", args.join(", "))
    }
}

/// Whether some type is covered by both targets, each written with the
/// type parameters of its own `impl`.
fn extension_targets_overlap(first: &[Ty], second: &[Ty]) -> bool {
    fn rename(ty: &Ty, prefix: &str) -> Ty {
        let mut mapping = HashMap::new();
        collect_param_names(ty, &mut mapping, prefix);
        substitute_params(ty, &mapping)
    }
    fn collect_param_names(ty: &Ty, found: &mut HashMap<String, Ty>, prefix: &str) {
        match ty {
            Ty::Param(name) => {
                found.insert(name.clone(), Ty::Param(format!("{prefix}{name}")));
            }
            Ty::List(inner) | Ty::Option(inner) => collect_param_names(inner, found, prefix),
            Ty::Map(a, b) | Ty::Result(a, b) => {
                collect_param_names(a, found, prefix);
                collect_param_names(b, found, prefix);
            }
            Ty::Tuple(parts) | Ty::Struct { args: parts, .. } | Ty::Enum { args: parts, .. } => {
                for part in parts {
                    collect_param_names(part, found, prefix);
                }
            }
            _ => {}
        }
    }
    fn substitute_params(ty: &Ty, mapping: &HashMap<String, Ty>) -> Ty {
        match ty {
            Ty::Param(name) => mapping.get(name).cloned().unwrap_or_else(|| ty.clone()),
            Ty::List(inner) => Ty::List(Box::new(substitute_params(inner, mapping))),
            Ty::Option(inner) => Ty::Option(Box::new(substitute_params(inner, mapping))),
            Ty::Map(a, b) => Ty::Map(
                Box::new(substitute_params(a, mapping)),
                Box::new(substitute_params(b, mapping)),
            ),
            Ty::Result(a, b) => Ty::Result(
                Box::new(substitute_params(a, mapping)),
                Box::new(substitute_params(b, mapping)),
            ),
            Ty::Tuple(parts) => Ty::Tuple(
                parts
                    .iter()
                    .map(|part| substitute_params(part, mapping))
                    .collect(),
            ),
            Ty::Struct { name, args } => Ty::Struct {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|part| substitute_params(part, mapping))
                    .collect(),
            },
            Ty::Enum { name, args } => Ty::Enum {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|part| substitute_params(part, mapping))
                    .collect(),
            },
            _ => ty.clone(),
        }
    }
    fn walk(ty: &Ty, subst: &HashMap<String, Ty>) -> Ty {
        match ty {
            Ty::Param(name) => match subst.get(name) {
                Some(next) => walk(next, subst),
                None => ty.clone(),
            },
            _ => ty.clone(),
        }
    }
    fn unify(a: &Ty, b: &Ty, subst: &mut HashMap<String, Ty>) -> bool {
        let (a, b) = (walk(a, subst), walk(b, subst));
        match (&a, &b) {
            (Ty::Param(x), Ty::Param(y)) if x == y => true,
            (Ty::Param(x), other) | (other, Ty::Param(x)) => {
                subst.insert(x.clone(), other.clone());
                true
            }
            (Ty::List(x), Ty::List(y)) | (Ty::Option(x), Ty::Option(y)) => unify(x, y, subst),
            (Ty::Map(xk, xv), Ty::Map(yk, yv)) | (Ty::Result(xk, xv), Ty::Result(yk, yv)) => {
                unify(xk, yk, subst) && unify(xv, yv, subst)
            }
            (Ty::Tuple(x), Ty::Tuple(y)) if x.len() == y.len() => {
                x.iter().zip(y).all(|(x, y)| unify(x, y, subst))
            }
            (Ty::Struct { name: nx, args: x }, Ty::Struct { name: ny, args: y })
            | (Ty::Enum { name: nx, args: x }, Ty::Enum { name: ny, args: y })
                if nx == ny && x.len() == y.len() =>
            {
                x.iter().zip(y).all(|(x, y)| unify(x, y, subst))
            }
            _ => a == b,
        }
    }
    if first.len() != second.len() {
        return false;
    }
    let mut subst = HashMap::new();
    first
        .iter()
        .zip(second)
        .all(|(x, y)| unify(&rename(x, "a:"), &rename(y, "b:"), &mut subst))
}

/// What the lowering files the methods of an `impl` of a built-in type
/// under: the module that adds them, the type and the type arguments as
/// written (`std/list::List<String>`).
pub fn extension_owner(imp: &ImplDecl) -> String {
    let args: Vec<String> = imp
        .target_args
        .iter()
        .map(|arg| rsc_parser::type_text(arg).unwrap_or_else(|| "?".to_string()))
        .collect();
    let args = if args.is_empty() {
        String::new()
    } else {
        format!("<{}>", args.join(", "))
    };
    format!("{}{}{}{}", imp.module, MODULE_SEPARATOR, imp.target, args)
}

/// The methods of the built-in types, sorted by name.
/// `check_instance_method` resolves a method of a built-in type only when it
/// is listed here, and a "no method" error shows the same list, so what the
/// compiler says a type has cannot drift from what it accepts.
const INT_METHODS: &[&str] = &[
    "abs",
    "compare",
    "max",
    "min",
    "to_base",
    "wrapping_add",
    "wrapping_mul",
    "wrapping_sub",
];
const FLOAT_METHODS: &[&str] = &[
    "abs",
    "ceil",
    "compare",
    "floor",
    "max",
    "min",
    "round",
    "to_exponential",
    "to_fixed",
];
/// The most fractional digits `f.to_fixed(places)` and
/// `f.to_exponential(places)` write.
const MAX_FLOAT_DIGITS: i64 = 100;
const DECIMAL_METHODS: &[&str] = &["abs", "ceil", "compare", "floor", "max", "min", "round"];
const BIG_INT_METHODS: &[&str] = &["compare", "max", "min"];
const BOOL_METHODS: &[&str] = &[];
const STRING_METHODS: &[&str] = &["compare", "len", "max", "min"];
const BYTES_METHODS: &[&str] = &[
    "contains",
    "ends_with",
    "index_of",
    "is_utf8",
    "last_index_of",
    "len",
    "read_int",
    "read_uint",
    "read_uvarint",
    "read_varint",
    "slice",
    "split",
    "starts_with",
    "to_base32",
    "to_base32_hex",
    "to_base64",
    "to_base64_url",
    "to_hex",
    "to_quoted_printable",
    "to_utf8",
];
const DATE_TIME_METHODS: &[&str] = &[
    "add_days",
    "add_months",
    "add_years",
    "compare",
    "date",
    "format",
    "hour",
    "max",
    "min",
    "minute",
    "nanosecond",
    "round",
    "second",
    "to_iso",
    "truncate",
    "unix",
];
const DATE_METHODS: &[&str] = &[
    "add_days",
    "add_months",
    "add_years",
    "at",
    "compare",
    "day",
    "days_until",
    "format",
    "iso_week",
    "max",
    "min",
    "month",
    "weekday",
    "year",
    "year_day",
];
const DURATION_METHODS: &[&str] = &[
    "abs", "compare", "hours", "max", "micros", "min", "minutes", "ms", "nanos", "round",
    "seconds", "truncate",
];
const ZONE_METHODS: &[&str] = &["offset"];
const HTML_METHODS: &[&str] = &["render"];
const LIST_METHODS: &[&str] = &["len", "pop", "push"];
const MAP_METHODS: &[&str] = &["len", "remove"];
/// `T?` and `Result` have no methods on purpose: `??`, `let ... else`,
/// `match` and `?` are the one way to handle them (see `method_hint`).
const OPTION_METHODS: &[&str] = &[];
const RESULT_METHODS: &[&str] = &[];

/// The static methods of the built-in types (`Int.parse(text)`), sorted by
/// name. `try_check_builtin_static` resolves only what is listed here.
const BUILTIN_STATIC_METHODS: &[(&str, &[&str])] = &[
    ("BigInt", &["from_int", "parse"]),
    ("Bool", &["parse"]),
    (
        "Bytes",
        &[
            "from_base32",
            "from_base32_hex",
            "from_base64",
            "from_base64_url",
            "from_hex",
            "from_int",
            "from_quoted_printable",
            "from_utf8",
            "from_uvarint",
            "from_varint",
        ],
    ),
    ("Date", &["from_parts", "parse"]),
    ("DateTime", &["from_unix", "parse"]),
    ("Decimal", &["from_int", "parse"]),
    (
        "Duration",
        &[
            "hours", "micros", "minutes", "ms", "nanos", "parse", "seconds",
        ],
    ),
    ("Float", &["from_decimal", "from_int", "parse"]),
    ("Html", &[]),
    ("Int", &["from_decimal", "from_float", "parse"]),
    ("Json", &[]),
    ("List", &[]),
    ("Map", &[]),
    ("String", &["from_code_points"]),
    ("Zone", &["named", "utc"]),
];

/// The functions and value constructors that are part of the language and
/// need no import. A call is checked as one of them only when it is listed.
const BUILTIN_FUNCTIONS: &[&str] = &[
    "assert",
    "assert_eq",
    "concurrent",
    "concurrent_each",
    "fuzz",
    "print",
    "println",
    "skip",
];
const BUILTIN_CONSTRUCTORS: &[&str] = &["Err", "Ok", "Some"];
/// The values that are part of the language (`true` and `false` are keywords).
const BUILTIN_VALUES: &[&str] = &["None"];

/// The names of the built-in types. A type name is read as one of them only
/// when it is listed.
const BUILTIN_TYPE_NAMES: &[&str] = &[
    "BigInt", "Bool", "Bytes", "Date", "DateTime", "Decimal", "Duration", "Float", "Html", "Int",
    "Json", "List", "Map", "Result", "SqlParam", "String", "Zone",
];

/// The names the type checker knows without a declaration, as it enforces
/// them: what is not listed here is not part of the language.
pub struct BuiltinSurface {
    pub type_names: &'static [&'static str],
    /// The methods of each built-in type, under the name the type is shown with.
    pub methods: Vec<(&'static str, &'static [&'static str])>,
    pub static_methods: &'static [(&'static str, &'static [&'static str])],
    pub functions: &'static [&'static str],
    pub constructors: &'static [&'static str],
    pub values: &'static [&'static str],
}

pub fn builtin_surface() -> BuiltinSurface {
    BuiltinSurface {
        type_names: BUILTIN_TYPE_NAMES,
        methods: vec![
            ("Bool", BOOL_METHODS),
            ("Bytes", BYTES_METHODS),
            ("Date", DATE_METHODS),
            ("DateTime", DATE_TIME_METHODS),
            ("Decimal", DECIMAL_METHODS),
            ("BigInt", BIG_INT_METHODS),
            ("Duration", DURATION_METHODS),
            ("Float", FLOAT_METHODS),
            ("Html", HTML_METHODS),
            ("Int", INT_METHODS),
            ("List", LIST_METHODS),
            ("Map", MAP_METHODS),
            ("Result", RESULT_METHODS),
            ("String", STRING_METHODS),
            ("T?", OPTION_METHODS),
            ("Zone", ZONE_METHODS),
        ],
        static_methods: BUILTIN_STATIC_METHODS,
        functions: BUILTIN_FUNCTIONS,
        constructors: BUILTIN_CONSTRUCTORS,
        values: BUILTIN_VALUES,
    }
}

/// "an `Int?`", "a `String?`".
fn article_and_type(ty: &Ty) -> String {
    let shown = ty.display();
    let article = if shown.starts_with(['A', 'E', 'I', 'O', 'U']) {
        "an"
    } else {
        "a"
    };
    format!("{article} `{shown}`")
}

/// How many method names a "no method" help lists before it says how many
/// more there are.
const MAX_LISTED_METHODS: usize = 16;

/// The methods of a built-in type, or `None` for a type whose methods are
/// declared in the program (`struct`, `enum`, `interface`).
fn builtin_methods(ty: &Ty) -> Option<&'static [&'static str]> {
    match ty {
        Ty::Struct { .. } | Ty::Enum { .. } | Ty::Interface { .. } | Ty::Error => None,
        Ty::Int => Some(INT_METHODS),
        Ty::Float => Some(FLOAT_METHODS),
        Ty::Decimal => Some(DECIMAL_METHODS),
        Ty::BigInt => Some(BIG_INT_METHODS),
        Ty::Bool => Some(BOOL_METHODS),
        Ty::String => Some(STRING_METHODS),
        Ty::Bytes => Some(BYTES_METHODS),
        Ty::DateTime => Some(DATE_TIME_METHODS),
        Ty::Date => Some(DATE_METHODS),
        Ty::Duration => Some(DURATION_METHODS),
        Ty::Zone => Some(ZONE_METHODS),
        Ty::Html => Some(HTML_METHODS),
        Ty::List(_) => Some(LIST_METHODS),
        Ty::Map(_, _) => Some(MAP_METHODS),
        Ty::Option(_) => Some(OPTION_METHODS),
        Ty::Result(_, _) => Some(RESULT_METHODS),
        Ty::Unit
        | Ty::Json
        | Ty::SqlParam
        | Ty::Tuple(_)
        | Ty::Fn { .. }
        | Ty::Param(_)
        | Ty::Dynamic
        | Ty::Var(_)
        | Ty::Never => Some(&[]),
    }
}

/// The standard modules that have functions: `http::json(...)`,
/// `crypto::hash(...)`, `json::encode(...)`.
const STD_FUNCTION_MODULES: &[&str] = &[
    "archive", "crypto", "encoding", "env", "errors", "html", "http", "image", "json", "mail",
    "math", "net", "path", "regex", "template", "url", "xml",
];

/// The functions of `std/json`, which the compiler has built in.
/// The `Error` of the standard modules, which `json::decode` and
/// `json::parse` return.
fn std_error_ty() -> Ty {
    Ty::Struct {
        name: "Error".to_string(),
        args: Vec::new(),
    }
}

const JSON_FUNCTION_NAMES: &[&str] = &["decode", "encode", "parse"];

fn builtin_static_methods(type_name: &str) -> Option<&'static [&'static str]> {
    if type_name == JSON_FUNCTIONS {
        return Some(JSON_FUNCTION_NAMES);
    }
    BUILTIN_STATIC_METHODS
        .iter()
        .find(|(name, _)| *name == type_name)
        .map(|(_, methods)| *methods)
}

/// A method name without case and underscores, so that `startsWith` and
/// `starts_with` compare equal.
fn normalized_method_name(name: &str) -> String {
    name.chars()
        .filter(|character| *character != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, left_char) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, right_char) in right.iter().enumerate() {
            let substitution = diagonal + usize::from(left_char != *right_char);
            diagonal = row[j + 1];
            row[j + 1] = substitution.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[right.len()]
}

/// The existing method the author most likely meant: the same name written
/// differently (`startsWith`), a longer or shorter form of it (`length`,
/// `to_uppercase`), or a typo of it.
fn closest_method<'a>(wanted: &str, available: &'a [String]) -> Option<&'a str> {
    let wanted = normalized_method_name(wanted);
    let rank = |candidate: &str| -> Option<usize> {
        let candidate = normalized_method_name(candidate);
        let shorter = wanted.len().min(candidate.len());
        if candidate == wanted {
            Some(0)
        } else if shorter >= 3 && (candidate.starts_with(&wanted) || wanted.starts_with(&candidate))
        {
            Some(1)
        } else if shorter <= 4 {
            // One letter apart is another method here, not a typo: `max` is
            // not `map`, `set` is not `get`.
            None
        } else {
            let distance = edit_distance(&wanted, &candidate);
            (distance <= 2).then_some(1 + distance)
        }
    };
    available
        .iter()
        .filter_map(|candidate| rank(candidate).map(|rank| (rank, candidate.as_str())))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, candidate)| candidate)
}

/// "`String` has these methods: `contains`, `ends_with`, ...", led by a "did
/// you mean" when one of them is close to `wanted`.
fn available_methods_help(type_name: &str, wanted: &str, available: &[String]) -> String {
    let listed: Vec<String> = available
        .iter()
        .take(MAX_LISTED_METHODS)
        .map(|method| format!("`{method}`"))
        .collect();
    let more = match available.len().saturating_sub(MAX_LISTED_METHODS) {
        0 => String::new(),
        hidden => format!(", and {hidden} more"),
    };
    let list = match available.len() {
        0 => format!("`{type_name}` has no methods"),
        1 => format!("`{type_name}` has this method: {}", listed[0]),
        _ => format!(
            "`{type_name}` has these methods: {}{more}",
            listed.join(", ")
        ),
    };
    match closest_method(wanted, available) {
        Some(closest) => format!("did you mean `{closest}`? {list}"),
        None => list,
    }
}

/// What RustScript has where Rust has the type `name`; `None` when `name` is
/// not a Rust type with a RustScript counterpart.
fn rust_type_help(name: &str) -> Option<String> {
    Some(match rustscript_type_for(name)? {
        "Map<K, V>" => {
            "the RustScript type is `Map<K, V>`; a map is written `{key: value}`, an empty one `{}`"
                .to_string()
        }
        "List<T>" => {
            "the RustScript type is `List<T>`; a list is written `[a, b]`, an empty one `[]`"
                .to_string()
        }
        "T?" => "an optional is written `T?`; its values are `Some(value)` and `None`".to_string(),
        rustscript => format!("the RustScript type is `{rustscript}`"),
    })
}

/// `rust_type_help` for a type annotation: with the type arguments the
/// author wrote, the help shows the whole RustScript type.
/// Like `expr_text`, and a short plain string literal as it was written,
/// for a help that shows a map key (`totals["pears"]`).
fn key_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::String(text, _)
            if text.len() <= 24
                && text
                    .chars()
                    .all(|c| c.is_alphanumeric() || " _-./:".contains(c)) =>
        {
            Some(format!("\"{text}\""))
        }
        other => expr_text(other),
    }
}

/// The operator other languages spell as a method of an integer.
fn bit_operator_of_method(method: &str) -> Option<&'static str> {
    Some(match method {
        "bit_and" | "bitand" => "&",
        "bit_or" | "bitor" => "|",
        "bit_xor" | "bitxor" | "xor" => "^",
        "shift_left" | "shl" => "<<",
        "shift_right" | "shr" => ">>",
        "bit_not" | "not" => "!",
        _ => return None,
    })
}

/// A condition as the program would write it, for a help: a name, a
/// comparison of two names or literals, or a negation of one.
fn condition_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Bool(value, _) => Some(value.to_string()),
        Expr::Unary {
            op: UnaryOp::Not,
            expr: inner,
            ..
        } => Some(format!("!{}", condition_text(inner)?)),
        Expr::Binary { op, lhs, rhs, .. } => Some(format!(
            "{} {} {}",
            condition_text(lhs)?,
            op.symbol(),
            condition_text(rhs)?
        )),
        other => expr_text(other),
    }
}

fn is_to_text_method(method: &str) -> bool {
    matches!(
        method,
        "to_string" | "to_str" | "to_s" | "to_text" | "toString" | "string" | "str"
    )
}

/// Text is built by interpolation, so a value has no method that returns it
/// as a `String`.
fn to_text_help(recv_ty: &Ty, receiver: Option<&str>) -> Option<String> {
    match recv_ty {
        Ty::Int
        | Ty::Float
        | Ty::Decimal
        | Ty::BigInt
        | Ty::Bool
        | Ty::Date
        | Ty::Duration
        | Ty::Zone => {
            let value = receiver.unwrap_or("value");
            Some(format!(
                "a value becomes text by interpolation: `\"${{{value}}}\"`"
            ))
        }
        Ty::String => {
            let text = receiver.unwrap_or("text");
            Some(format!(
                "`{text}` is already a `String`, there is nothing to convert: write `{text}`"
            ))
        }
        Ty::DateTime => {
            let moment = receiver.unwrap_or("moment");
            Some(format!(
                "a `DateTime` becomes text with `{moment}.to_iso()`, or inside a string with `\"${{{moment}.to_iso()}}\"`"
            ))
        }
        _ => None,
    }
}

/// `Unit`, `void` and the like name "no value", which has one spelling.
fn no_value_type_help(name: &str) -> Option<String> {
    matches!(name, "Unit" | "Void" | "void" | "Nothing" | "Null").then(|| {
        "the type of \"no value\" is written `()`: `-> Result<(), Error>`; a function that returns nothing needs no `->` at all"
            .to_string()
    })
}

fn rust_type_annotation_help(name: &str, args: &[Ty]) -> Option<String> {
    let rustscript = rustscript_type_for(name)?;
    let complete = !args.iter().any(|arg| arg.display().contains("<error>"));
    let written = match (rustscript, args) {
        ("Map<K, V>", [key, value]) if complete => {
            Some(format!("Map<{}, {}>", key.display(), value.display()))
        }
        ("List<T>", [element]) if complete => Some(format!("List<{}>", element.display())),
        ("T?", [inner]) if complete => Some(format!("{}?", inner.display())),
        _ => None,
    };
    let lead = match rustscript {
        "T?" => "an optional is written `T?`".to_string(),
        rustscript => format!("the RustScript type is `{rustscript}`"),
    };
    Some(match written {
        Some(written) => format!("{lead}: write `{written}`"),
        None => lead,
    })
}

/// Rust builds an empty collection or string with a constructor
/// (`Vec::new()`, `Map::new()`, `String::new()`); RustScript writes the
/// empty literal. `None` when `type_name.method` is not such a constructor.
fn empty_literal_help(type_name: &str, method: &str) -> Option<String> {
    if !matches!(method, "new" | "default" | "with_capacity") {
        return None;
    }
    let rust_name = rustscript_type_for(type_name);
    let empty = match rust_name.unwrap_or(type_name) {
        "List<T>" | "List" => {
            "an empty list is written `[]`, with the type on the binding: `var items: List<String> = []`"
        }
        "Map<K, V>" | "Map" => {
            "an empty map is written `{}`, with the type on the binding: `var totals: Map<String, Int> = {}`"
        }
        "String" => "an empty string is written `\"\"`: `var text = \"\"`",
        _ => return None,
    };
    Some(match rust_name {
        Some(rustscript) => format!("`{type_name}` is `{rustscript}` in RustScript: {empty}"),
        None => empty.to_string(),
    })
}

/// The value of an `Int` literal, with its sign.
fn int_literal(value: &Expr) -> Option<i64> {
    match value {
        Expr::Int(number, _) => Some(*number),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr,
            ..
        } => match expr.as_ref() {
            Expr::Int(number, _) => number.checked_neg(),
            _ => None,
        },
        _ => None,
    }
}

/// How to turn the `Int` expression `value` into a `Decimal`.
fn int_to_decimal_help(value: &Expr) -> String {
    let literal = match value {
        Expr::Int(number, _) => Some(number.to_string()),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr,
            ..
        } => match expr.as_ref() {
            Expr::Int(number, _) => Some(format!("-{number}")),
            _ => None,
        },
        _ => None,
    };
    match (literal, expr_text(value)) {
        (Some(number), _) => format!("write the number as a `Decimal`, `{number}d`"),
        (None, Some(text)) => {
            format!("`{text}` is an `Int`, convert it with `Decimal.from_int({text})`")
        }
        (None, None) => "convert the `Int` with `Decimal.from_int(...)`".to_string(),
    }
}

/// Why there is no `Decimal.from_float`, and what does the job.
fn float_to_decimal_help(number: &str) -> String {
    format!(
        "not every `Float` is a decimal number (`NaN`, infinity), so the way goes through its text: `Decimal.parse(\"${{{number}}}\")` returns a `Decimal?`"
    )
}

/// The source text of a simple expression, for a help that shows the fix with
/// the author's own names (`Decimal.from_int(line.qty)`).
/// How the callee of a call is written.
fn callee_text(callee: &Expr) -> String {
    match callee {
        Expr::Path(segments, _) => segments.join("::"),
        other => expr_text(other).unwrap_or_else(|| "...".to_string()),
    }
}

/// A call whose type arguments reach the leaf at run time.
struct PendingTypeArgs {
    span: Span,
    /// How the call is written: `json::decode`, `Http.post_json`.
    callee: String,
    /// The type of each type parameter, in declaration order.
    types: Vec<Ty>,
    /// Whether the leaf decodes into the type parameter at that place: it
    /// is named by the return type.
    decoded: Vec<bool>,
    /// The arguments as written, for the help.
    args: Vec<String>,
}

/// Whether `ty` names the type parameter `param`.
fn mentions_param(ty: &Ty, param: &str) -> bool {
    match ty {
        Ty::Param(name) => name == param,
        Ty::List(inner) | Ty::Option(inner) => mentions_param(inner, param),
        Ty::Map(key, value) | Ty::Result(key, value) => {
            mentions_param(key, param) || mentions_param(value, param)
        }
        Ty::Tuple(parts)
        | Ty::Struct { args: parts, .. }
        | Ty::Enum { args: parts, .. }
        | Ty::Interface { args: parts, .. } => parts.iter().any(|part| mentions_param(part, param)),
        Ty::Fn { params, ret, .. } => {
            params.iter().any(|part| mentions_param(part, param)) || mentions_param(ret, param)
        }
        _ => false,
    }
}

/// Whether `ty` or a type inside it is one that `wanted` picks.
fn has_part(ty: &Ty, wanted: &dyn Fn(&Ty) -> bool) -> bool {
    if wanted(ty) {
        return true;
    }
    match ty {
        Ty::List(inner) | Ty::Option(inner) => has_part(inner, wanted),
        Ty::Map(key, value) | Ty::Result(key, value) => {
            has_part(key, wanted) || has_part(value, wanted)
        }
        Ty::Tuple(parts)
        | Ty::Struct { args: parts, .. }
        | Ty::Enum { args: parts, .. }
        | Ty::Interface { args: parts, .. } => parts.iter().any(|part| has_part(part, wanted)),
        Ty::Fn { params, ret, .. } => {
            params.iter().any(|part| has_part(part, wanted)) || has_part(ret, wanted)
        }
        _ => false,
    }
}

fn arg_text(expr: &Expr) -> String {
    expr_text(expr).unwrap_or_else(|| "...".to_string())
}

fn expr_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Ident(name, _) => Some(name.clone()),
        Expr::SelfVal(_) => Some("self".to_string()),
        Expr::Int(value, _) => Some(value.to_string()),
        Expr::Float(value, _) => Some(format!("{value:?}")),
        Expr::String(text, _) if !text.contains(['"', '\\', '\n', '$']) => {
            Some(format!("\"{text}\""))
        }
        Expr::Index { base, index, .. } => {
            Some(format!("{}[{}]", expr_text(base)?, expr_text(index)?))
        }
        Expr::Field {
            base,
            field,
            optional: false,
            ..
        } => Some(format!("{}.{field}", expr_text(base)?)),
        Expr::MethodCall {
            receiver,
            method,
            optional: false,
            type_args,
            args,
            ..
        } if type_args.is_empty() && args.is_empty() => {
            Some(format!("{}.{method}()", expr_text(receiver)?))
        }
        _ => None,
    }
}

const LIST_FUNCTION_MESSAGE: &str = "the usual way to change a list is `for`";

fn is_list_function_name(name: &str) -> bool {
    matches!(name, "map" | "filter")
}

/// The text of an expression that is safe to copy into a help: one operator
/// between operands that need no parentheses, or a name or a field.
fn simple_expression_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Binary { lhs, rhs, .. }
            if !matches!(lhs.as_ref(), Expr::Binary { .. })
                && !matches!(rhs.as_ref(), Expr::Binary { .. }) =>
        {
            condition_text(expr)
        }
        Expr::Binary { .. } => None,
        other => condition_text(other),
    }
}

/// An integer written in the program, `5` or `-5`, as it is written.
fn integer_literal_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Int(value, _) => Some(value.to_string()),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => match inner.as_ref() {
            Expr::Int(value, _) => Some(format!("-{value}")),
            _ => None,
        },
        _ => None,
    }
}

/// The operands of a chain of `+`, left to right.
fn operands_of_a_chain_of_additions<'a>(expr: &'a Expr, operands: &mut Vec<&'a Expr>) {
    match expr {
        Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
            ..
        } => {
            operands_of_a_chain_of_additions(lhs, operands);
            operands_of_a_chain_of_additions(rhs, operands);
        }
        other => operands.push(other),
    }
}

/// A struct's name, its type parameters, and each field default with the field type.
type StructDefaults = (String, Vec<String>, Vec<(Ty, Expr)>);

fn collect_pattern_names(pat: &Pattern, names: &mut Vec<String>) {
    match pat {
        Pattern::Wildcard(_) | Pattern::Literal(_) => {}
        Pattern::Ident(name, _) => names.push(name.clone()),
        Pattern::Tuple(parts, _)
        | Pattern::List {
            elements: parts, ..
        } => {
            for part in parts {
                collect_pattern_names(part, names);
            }
        }
        Pattern::Variant { kind, .. } => match kind {
            VariantPatternKind::Unit => {}
            VariantPatternKind::Tuple(parts) => {
                for part in parts {
                    collect_pattern_names(part, names);
                }
            }
            VariantPatternKind::Struct { fields, .. } => {
                for field in fields {
                    match &field.pattern {
                        Some(part) => collect_pattern_names(part, names),
                        None => names.push(field.name.clone()),
                    }
                }
            }
        },
    }
}

fn expected_arguments(min: usize, max: usize) -> String {
    match (min, max) {
        (1, 1) => "1 argument".to_string(),
        (min, max) if min == max => format!("{max} arguments"),
        (min, max) => format!("{min} to {max} arguments"),
    }
}

const DUPLICATE_DEFINITION_HELP: &str = "give one of the two another name";

/// The errors, then the warnings, of the module.
pub fn check_module(module: &Module) -> (TypeEnv, Vec<Diagnostic>) {
    check_module_scoped(module, ExtensionScopes::default())
}

/// [`check_module`] for files that import the modules `scopes` lists.
pub fn check_module_scoped(module: &Module, scopes: ExtensionScopes) -> (TypeEnv, Vec<Diagnostic>) {
    let mut checker = TypeChecker::new();
    checker.extension_scopes = scopes;
    checker.collect_declarations(module);
    checker.declarations_known = true;
    for (ty, span) in std::mem::take(&mut checker.comparisons_to_check) {
        checker.require_comparable(&ty, span);
    }
    checker.check_bodies(module);
    checker.report_pending_bounds();
    let mut diagnostics = checker.diagnostics;
    diagnostics.append(&mut checker.warnings);
    (checker.env, diagnostics)
}

#[derive(Debug, Clone)]
struct LocalBinding {
    ty: Ty,
    mutable: bool,
    /// The place in `TypeChecker::tracked` when the binding is followed to see whether it is
    /// read (a pattern) or changed (a `var`).
    tracked: Option<usize>,
    /// The value of a `let` whose initializer is a constant: a `requires`
    /// condition is evaluated on it at a call.
    constant: Option<requires::Const>,
    /// A parameter of the function or closure.
    parameter: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackedKind {
    Pattern,
    ShorthandField,
    Var,
}

/// A name that must be read (a binding of a pattern) or changed (a `var`) for it to be needed.
#[derive(Debug, Clone)]
struct TrackedBinding {
    name: String,
    span: Span,
    kind: TrackedKind,
    read: bool,
    changed: bool,
}

fn signature_types(sig: &FnSig) -> Vec<&TypeExpr> {
    sig.params
        .iter()
        .map(|param| &param.ty)
        .chain(sig.return_type.as_ref())
        .collect()
}

fn collect_named_types(ty: &TypeExpr, names: &mut Vec<String>) {
    match ty {
        TypeExpr::Unit(_) => {}
        TypeExpr::Named { name, args, .. } => {
            names.push(name.clone());
            for arg in args {
                collect_named_types(arg, names);
            }
        }
        TypeExpr::Optional(inner, _) => collect_named_types(inner, names),
        TypeExpr::Tuple(parts, _) => {
            for part in parts {
                collect_named_types(part, names);
            }
        }
        TypeExpr::Fn { params, ret, .. } => {
            for param in params {
                collect_named_types(param, names);
            }
            collect_named_types(ret, names);
        }
    }
}

struct TypeChecker {
    env: TypeEnv,
    extension_scopes: ExtensionScopes,
    /// The module of every struct, for the fields that are private to it.
    struct_modules: HashMap<String, String>,
    /// The module of every inherent method declared without `pub`, by the
    /// type and the method.
    private_methods: HashMap<(String, String), String>,
    subst: HashMap<u32, Ty>,
    next_var: u32,
    scopes: Vec<HashMap<String, LocalBinding>>,
    current_fn_name: String,
    current_fn_sig_span: Option<Span>,
    current_fn_had_caps: bool,
    current_ret: Ty,
    allowed_caps: BTreeSet<String>,
    closure_cap_collector: Option<(Option<BTreeSet<String>>, BTreeSet<String>)>,
    mocked_caps: Vec<String>,
    in_mock_arm: bool,
    in_test: bool,
    loop_depth: usize,
    closure_depth: usize,
    closure_scope_floors: Vec<usize>,
    /// The bindings of the function being checked that are followed for use.
    tracked: Vec<TrackedBinding>,
    /// The effects the function being checked has used, by a call or by a closure.
    used_fn_caps: BTreeSet<String>,
    /// Whether a part of the function being checked was replaced by an error that another phase
    /// reported, so that what it held is not known to be read or to use an effect.
    skipped_part: bool,
    /// Spans of the definitions that repeat the name of an earlier one. They
    /// are reported once and then left out, so the first definition stays
    /// the meaning of the name.
    duplicate_definitions: BTreeSet<Span>,
    defaults_naming_a_parameter: BTreeSet<Span>,
    /// Set while the base of an assignment target or of a `mut self` call is
    /// checked: an index on the way is the element, not an optional.
    place_chain: bool,
    /// What the type parameters of the function being checked must support.
    /// `None` outside the body of a function.
    current_bounds: Option<HashMap<String, Bound>>,
    /// The bounds of the generics that calls name, checked when the types of
    /// the whole function are known.
    pending_bounds: Vec<PendingBound>,
    /// The types that `Sql.query<T>` and `Sql.query_optional<T>` calls
    /// answer, checked when the types of the whole function are known.
    pending_sql_rows: Vec<(Ty, Span)>,
    /// The type arguments of the calls that [`TypeEnv::call_type_args`]
    /// records, resolved when the types of the whole function are known.
    pending_type_args: Vec<PendingTypeArgs>,
    statement_ifs: BTreeSet<Span>,
    /// Functions whose call changes nothing: no capability, no printing.
    pure_functions: HashSet<String>,
    /// Set once every struct and enum has its fields, so that a type can be
    /// asked whether its values compare.
    declarations_known: bool,
    comparisons_to_check: Vec<(Ty, Span)>,
    comparisons_reported: BTreeSet<Span>,
    /// Calls whose named arguments are already reported, so that every call
    /// is reported once.
    named_arguments_reported: BTreeSet<Span>,
    /// `Patch<T?>` types already reported: a type is lowered more than once.
    optional_patches_reported: BTreeSet<Span>,
    diagnostics: Vec<Diagnostic>,
    /// Advice about a valid program. Kept apart from `diagnostics` because the
    /// checks that ask "did this unit have an error" must not count it.
    warnings: Vec<Diagnostic>,
}

impl TypeChecker {
    fn is_sql_param_compatible(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Int
            | Ty::Float
            | Ty::Decimal
            | Ty::BigInt
            | Ty::Bool
            | Ty::String
            | Ty::Bytes
            | Ty::DateTime
            | Ty::Date
            | Ty::Duration
            | Ty::Zone
            | Ty::SqlParam
            | Ty::Var(_) => true,
            Ty::Enum { name, .. } => self
                .env
                .enums
                .get(name)
                .is_some_and(|info| self.variant_with_data(info).is_none()),
            Ty::Option(inner) => self.is_sql_param_compatible(inner),
            _ => false,
        }
    }

    fn variant_with_data<'a>(&self, info: &'a EnumInfo) -> Option<&'a String> {
        info.variant_order
            .iter()
            .find(|variant| !matches!(info.variants.get(*variant), Some(VariantInfo::Unit)))
    }

    /// The enum that `ty` is or holds as `T?`, and its first variant that carries data.
    fn enum_with_data(&self, ty: &Ty) -> Option<(String, String)> {
        match ty {
            Ty::Option(inner) => self.enum_with_data(inner),
            Ty::Enum { name, .. } => {
                let info = self.env.enums.get(name)?;
                let variant = self.variant_with_data(info)?;
                Some((
                    rsc_diagnostics::display_name(name).to_string(),
                    variant.clone(),
                ))
            }
            _ => None,
        }
    }

    /// `Sql.query<T>` and `Sql.query_optional<T>` read each row into `T`,
    /// which holds no enum with a variant that carries data.
    fn check_sql_row_type(&mut self, returned: &Ty, span: Span) {
        let row = match self.resolve(returned) {
            Ty::Result(ok, _) => match *ok {
                Ty::List(row) | Ty::Option(row) => self.resolve(&row),
                _ => return,
            },
            _ => return,
        };
        let help = "store the data in columns of its own, or map it to an enum whose variants carry no data";
        if let Some((shown, variant)) = self.enum_with_data(&row) {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!(
                        "`{shown}` cannot be read from SQL: it has the variant `{variant}`, which carries data"
                    ),
                    span,
                )
                .with_help(help),
            );
            return;
        }
        let Ty::Struct { name, .. } = row else {
            return;
        };
        let Some(info) = self.env.structs.get(&name).cloned() else {
            return;
        };
        let shown_struct = rsc_diagnostics::display_name(&name).to_string();
        for field in &info.fields {
            if let Some((shown, variant)) = self.enum_with_data(&field.ty) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "field `{shown_struct}.{}` cannot be read from SQL: `{shown}` has the variant `{variant}`, which carries data",
                            field.name
                        ),
                        span,
                    )
                    .with_help(help),
                );
            }
        }
    }

    /// Records the resolved type arguments of a call for the lowering; a
    /// type the leaf decodes into that nothing fixed is an error, and so is
    /// a type parameter of the function around the call, which has no type
    /// at run time.
    fn record_call_type_args(&mut self, pending: PendingTypeArgs) {
        let types: Vec<Ty> = pending.types.iter().map(|ty| self.resolve(ty)).collect();
        let unfixed = types.iter().zip(&pending.decoded).any(|(ty, decoded)| {
            *decoded && has_part(ty, &|part| matches!(part, Ty::Var(_) | Ty::Param(_)))
        });
        let errored = types
            .iter()
            .any(|ty| has_part(ty, &|part| matches!(part, Ty::Error)));
        if unfixed && !errored {
            self.report_unfixed_type_args(&pending, &types);
        }
        self.env.call_type_args.insert(pending.span, types);
    }

    fn report_unfixed_type_args(&mut self, pending: &PendingTypeArgs, types: &[Ty]) {
        let call_args = pending.args.join(", ");
        let shown: Vec<String> = types
            .iter()
            .zip(&pending.decoded)
            .map(|(ty, decoded)| match ty {
                Ty::Var(_) | Ty::Param(_) if *decoded => "Degree".to_string(),
                ty if has_part(ty, &|part| matches!(part, Ty::Var(_))) => "_".to_string(),
                ty => rsc_diagnostics::display_name(&ty.display()).to_string(),
            })
            .collect();
        let example = format!("{}<{}>({call_args})", pending.callee, shown.join(", "));
        let (message, help) = if pending.callee == "json::decode" {
            let raw = pending.args.first().map_or("raw", String::as_str);
            (
                "`json::decode` needs the type it reads the text into".to_string(),
                format!(
                    "name the type in the call, as in `{example}` for a struct `Degree`; for a value of unknown shape use `json::parse({raw})`, which returns a `Json`"
                ),
            )
        } else {
            (
                format!("`{}` needs the type it decodes into", pending.callee),
                format!("name the type in the call, as in `{example}` for a struct `Degree`"),
            )
        };
        self.diagnostics
            .push(Diagnostic::error("typeck", message, pending.span).with_help(help));
    }

    fn new() -> Self {
        Self {
            env: TypeEnv {
                consts: HashMap::new(),
                structs: HashMap::new(),
                enums: HashMap::new(),
                interfaces: HashMap::new(),
                interface_impls: BTreeSet::new(),
                capabilities: HashMap::new(),
                functions: HashMap::new(),
                methods: HashMap::new(),
                list_for_spans: BTreeSet::new(),
                try_chain_spans: BTreeSet::new(),
                concurrent_thunk_spans: BTreeSet::new(),
                extensions: HashMap::new(),
                extension_calls: BTreeMap::new(),
                guarded_native_calls: BTreeMap::new(),
                place_index_spans: BTreeSet::new(),
                method_defaults: BTreeMap::new(),
                call_type_args: BTreeMap::new(),
                fuzz_inputs: BTreeMap::new(),
            },
            extension_scopes: ExtensionScopes::default(),
            struct_modules: HashMap::new(),
            private_methods: HashMap::new(),
            subst: HashMap::new(),
            next_var: 0,
            scopes: vec![HashMap::new()],
            current_fn_name: String::new(),
            current_fn_sig_span: None,
            current_fn_had_caps: false,
            current_ret: Ty::Unit,
            allowed_caps: BTreeSet::new(),
            closure_cap_collector: None,
            mocked_caps: Vec::new(),
            named_arguments_reported: BTreeSet::new(),
            optional_patches_reported: BTreeSet::new(),
            in_mock_arm: false,
            in_test: false,
            loop_depth: 0,
            closure_depth: 0,
            closure_scope_floors: Vec::new(),
            tracked: Vec::new(),
            used_fn_caps: BTreeSet::new(),
            skipped_part: false,
            duplicate_definitions: BTreeSet::new(),
            defaults_naming_a_parameter: BTreeSet::new(),
            place_chain: false,
            current_bounds: None,
            pending_bounds: Vec::new(),
            pending_sql_rows: Vec::new(),
            pending_type_args: Vec::new(),
            statement_ifs: BTreeSet::new(),
            pure_functions: HashSet::new(),
            declarations_known: false,
            comparisons_to_check: Vec::new(),
            comparisons_reported: BTreeSet::new(),
            diagnostics: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn report_leaving_mock_arm(&mut self, form: &str, span: Span) {
        if self.in_mock_arm {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!(
                        "`{form}` in a `mock` arm leaves the function that calls the mock, not the arm"
                    ),
                    span,
                )
                .with_help("the last expression of the arm is its result: write it without `return` or `?`"),
            );
        }
    }

    fn fresh_var(&mut self) -> Ty {
        let id = self.next_var;
        self.next_var += 1;
        Ty::Var(id)
    }

    fn resolve(&self, ty: &Ty) -> Ty {
        match ty {
            Ty::Var(id) => {
                if let Some(next) = self.subst.get(id) {
                    self.resolve(next)
                } else {
                    Ty::Var(*id)
                }
            }
            Ty::List(inner) => Ty::List(Box::new(self.resolve(inner))),
            Ty::Map(k, v) => Ty::Map(Box::new(self.resolve(k)), Box::new(self.resolve(v))),
            Ty::Option(inner) => Ty::Option(Box::new(self.resolve(inner))),
            Ty::Result(ok, err) => {
                Ty::Result(Box::new(self.resolve(ok)), Box::new(self.resolve(err)))
            }
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.resolve(t)).collect()),
            Ty::Struct { name, args } => Ty::Struct {
                name: name.clone(),
                args: args.iter().map(|t| self.resolve(t)).collect(),
            },
            Ty::Enum { name, args } => Ty::Enum {
                name: name.clone(),
                args: args.iter().map(|t| self.resolve(t)).collect(),
            },
            Ty::Interface { name, args } => Ty::Interface {
                name: name.clone(),
                args: args.iter().map(|t| self.resolve(t)).collect(),
            },
            Ty::Fn { params, ret, caps } => Ty::Fn {
                params: params.iter().map(|t| self.resolve(t)).collect(),
                ret: Box::new(self.resolve(ret)),
                caps: caps.clone(),
            },
            other => other.clone(),
        }
    }

    fn occurs(&self, var_id: u32, ty: &Ty) -> bool {
        match self.resolve(ty) {
            Ty::Var(id) => id == var_id,
            Ty::List(t) | Ty::Option(t) => self.occurs(var_id, &t),
            Ty::Map(k, v) | Ty::Result(k, v) => self.occurs(var_id, &k) || self.occurs(var_id, &v),
            Ty::Tuple(ts) => ts.iter().any(|t| self.occurs(var_id, t)),
            Ty::Struct { args, .. } | Ty::Enum { args, .. } | Ty::Interface { args, .. } => {
                args.iter().any(|t| self.occurs(var_id, t))
            }
            Ty::Fn { params, ret, .. } => {
                params.iter().any(|t| self.occurs(var_id, t)) || self.occurs(var_id, &ret)
            }
            _ => false,
        }
    }

    fn unify(&mut self, expected: &Ty, actual: &Ty, span: Span) -> bool {
        let exp = self.resolve(expected);
        let act = self.resolve(actual);

        if exp == act
            || exp == Ty::Error
            || act == Ty::Error
            || exp == Ty::Dynamic
            || act == Ty::Dynamic
            || act == Ty::Never
            || exp == Ty::Never
        {
            return true;
        }

        // Allow scalar primitives & optional scalars to pass directly as `SqlParam` without wrapper noise
        if exp == Ty::SqlParam && self.is_sql_param_compatible(&act) {
            return true;
        }
        if act == Ty::SqlParam && self.is_sql_param_compatible(&exp) {
            return true;
        }
        let sql_param_of = match (&exp, &act) {
            (Ty::SqlParam, other) | (other, Ty::SqlParam) => self.enum_with_data(other),
            _ => None,
        };
        if let Some((shown, variant)) = sql_param_of {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{shown}` is not a `SqlParam`: its variant `{variant}` carries data"),
                    span,
                )
                .with_help(
                    "store the data in columns of its own, or map it to an enum whose variants carry no data",
                ),
            );
            return false;
        }

        match (&exp, &act) {
            (Ty::Var(id), other) => {
                if !self.occurs(*id, other) {
                    self.subst.insert(*id, other.clone());
                    return true;
                }
            }
            (other, Ty::Var(id)) => {
                if !self.occurs(*id, other) {
                    self.subst.insert(*id, other.clone());
                    return true;
                }
            }
            (Ty::List(a), Ty::List(b)) | (Ty::Option(a), Ty::Option(b)) => {
                return self.unify(a, b, span);
            }
            (Ty::Map(k1, v1), Ty::Map(k2, v2)) | (Ty::Result(k1, v1), Ty::Result(k2, v2)) => {
                let ok_k = self.unify(k1, k2, span);
                let ok_v = self.unify(v1, v2, span);
                return ok_k && ok_v;
            }
            (Ty::Tuple(a), Ty::Tuple(b)) if a.len() == b.len() => {
                let mut ok = true;
                for (x, y) in a.iter().zip(b.iter()) {
                    ok &= self.unify(x, y, span);
                }
                return ok;
            }
            (Ty::Struct { name: n1, args: a1 }, Ty::Struct { name: n2, args: a2 })
            | (Ty::Enum { name: n1, args: a1 }, Ty::Enum { name: n2, args: a2 })
            | (Ty::Interface { name: n1, args: a1 }, Ty::Interface { name: n2, args: a2 })
                if n1 == n2 && a1.len() == a2.len() =>
            {
                let mut ok = true;
                for (x, y) in a1.iter().zip(a2.iter()) {
                    ok &= self.unify(x, y, span);
                }
                return ok;
            }
            (
                Ty::Interface {
                    name: iface_name, ..
                },
                Ty::Struct {
                    name: target_name, ..
                },
            )
            | (
                Ty::Interface {
                    name: iface_name, ..
                },
                Ty::Enum {
                    name: target_name, ..
                },
            ) => {
                if self
                    .env
                    .interface_impls
                    .contains(&(iface_name.clone(), target_name.clone()))
                {
                    return true;
                }
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("type `{target_name}` does not implement interface `{iface_name}`"),
                        span,
                    )
                    .with_expected_found(iface_name.clone(), target_name.clone())
                    .with_help(format!(
                        "add `impl {iface_name} for {target_name} {{ ... }}`"
                    )),
                );
                return false;
            }
            (
                Ty::Fn {
                    params: p1,
                    ret: r1,
                    caps: c1,
                },
                Ty::Fn {
                    params: p2,
                    ret: r2,
                    caps: c2,
                },
            ) if p1.len() == p2.len() => {
                let mut ok = true;
                for (x, y) in p1.iter().zip(p2.iter()) {
                    // A parameter is handed in, so the expected function's
                    // parameter must fit the one the actual function takes.
                    ok &= self.unify(y, x, span);
                }
                ok &= self.unify(r1, r2, span);
                let missing: Vec<&String> = c2.difference(c1).collect();
                if !missing.is_empty() {
                    self.report_capability_smuggled(&exp, c1, &missing, span);
                    ok = false;
                }
                return ok;
            }
            _ => {}
        }

        let mut diag = Diagnostic::error(
            "typeck",
            format!(
                "type mismatch: expected `{}`, found `{}`",
                exp.display(),
                act.display()
            ),
            span,
        )
        .with_expected_found(exp.display(), act.display());

        if exp == Ty::Decimal && act == Ty::Float {
            diag = diag.with_help("append `d` for an exact `Decimal` literal (e.g. `19.99d`)");
        } else if exp == Ty::Decimal && act == Ty::Int {
            diag = diag.with_help(
                "convert the `Int` with `Decimal.from_int(...)`, or write a number as a `Decimal` literal (`2d`)",
            );
        } else if exp == Ty::Int && act == Ty::Decimal {
            diag = diag.with_help(
                "a `Decimal` becomes an `Int` only on purpose: `Int.from_decimal(...)` cuts off the fraction (round first with `.round(0)` for the nearest `Int`), or make the target a `Decimal`",
            );
        } else if exp == Ty::BigInt && act == Ty::Int {
            diag = diag.with_help("convert the `Int` with `BigInt.from_int(...)`");
        } else if exp == Ty::Int && act == Ty::BigInt {
            diag = diag.with_help(
                "a `BigInt` becomes an `Int` only when it fits: `b.to_int()` (after `use std/math`) returns an `Int?`, or make the target a `BigInt`",
            );
        } else if exp == Ty::Float && act == Ty::Int {
            diag = diag.with_help(
                "convert the `Int` with `Float.from_int(...)`, or write a number as a `Float` literal (`2.0`)",
            );
        } else if exp == Ty::Float && act == Ty::Decimal {
            diag = diag.with_help("convert the `Decimal` with `Float.from_decimal(...)`");
        } else if exp == Ty::Int && act == Ty::Float {
            diag = diag.with_help(
                "a `Float` becomes an `Int` only on purpose: `Int.from_float(...)` cuts off the fraction, `.round()` gives the nearest `Int`",
            );
        } else if matches!(exp, Ty::Option(_)) {
            diag = diag.with_help("wrap the value in `Some(...)` or use `None`");
        }

        self.diagnostics.push(diag);
        false
    }

    /// `unify` for the type of `value`. When an `Int` stands where a
    /// `Decimal` is needed, the help shows the conversion of `value` itself.
    /// A function value whose effects the expected function type does not
    /// list: calling it through that type would run the effect in a place
    /// that never declared it.
    fn report_capability_smuggled(
        &mut self,
        expected: &Ty,
        allowed: &BTreeSet<String>,
        missing: &[&String],
        span: Span,
    ) {
        let names: Vec<String> = missing.iter().map(|c| format!("`{c}`")).collect();
        let (noun, list) = match names.as_slice() {
            [one] => ("capability", one.clone()),
            [init @ .., last] => ("capabilities", format!("{} and {last}", init.join(", "))),
            [] => return,
        };
        let shown = expected.display();
        let widened = match expected {
            Ty::Fn { params, ret, .. } => Ty::Fn {
                params: params.clone(),
                ret: ret.clone(),
                caps: allowed
                    .iter()
                    .cloned()
                    .chain(missing.iter().map(|c| (*c).clone()))
                    .collect(),
            }
            .display(),
            _ => shown.clone(),
        };
        let bangs: Vec<String> = missing.iter().map(|c| format!("!{c}")).collect();
        self.diagnostics.push(
            Diagnostic::error(
                "capability",
                format!(
                    "this function uses {noun} {list}, which the function type `{shown}` does not allow"
                ),
                span,
            )
            .with_help(format!(
                "add `{}` to the function type, as in `{widened}`, so whoever calls it must have the effect too",
                bangs.join(", ")
            )),
        );
    }

    /// An argument of a capability method or of a function or method of a
    /// standard module or leaf. Their code is native: it calls a function
    /// argument itself (while the call runs, or for `http::sse_stream` while
    /// the response is sent) and never hands it to RustScript code, so the
    /// effects of that function are the caller's: they are required where
    /// the call is written, as if the caller called the function itself.
    fn check_argument_of_native_call(&mut self, expected: &Ty, arg: &CallArg) {
        let actual = self.check_expr(&arg.value, Some(expected));
        let expected = match (self.resolve(expected), self.resolve(&actual)) {
            (
                Ty::Fn { params, ret, caps },
                Ty::Fn {
                    caps: used,
                    params: used_params,
                    ..
                },
            ) if params.len() == used_params.len() && !used.is_subset(&caps) => {
                for cap in used.difference(&caps) {
                    self.require_capability(cap, arg.span);
                }
                Ty::Fn {
                    params,
                    ret,
                    caps: caps.union(&used).cloned().collect(),
                }
            }
            _ => expected.clone(),
        };
        self.unify_value(&expected, &actual, &arg.value, arg.span);
    }

    fn unify_value(&mut self, expected: &Ty, actual: &Ty, value: &Expr, span: Span) -> bool {
        let int_for_decimal =
            self.resolve(expected) == Ty::Decimal && self.resolve(actual) == Ty::Int;
        let unified = self.unify(expected, actual, span);
        if !unified
            && int_for_decimal
            && let Some(mismatch) = self.diagnostics.pop()
        {
            self.diagnostics
                .push(mismatch.with_help(int_to_decimal_help(value)));
        }
        unified
    }

    /// `Int` and `Decimal` in one operation: reported once, at the `Int`
    /// operand, with its conversion. Returns whether the operands were this
    /// mix.
    fn report_int_mixed_with_decimal(
        &mut self,
        lhs: &Expr,
        lhs_ty: &Ty,
        rhs: &Expr,
        rhs_ty: &Ty,
    ) -> bool {
        let int_operand = match (self.resolve(lhs_ty), self.resolve(rhs_ty)) {
            (Ty::Int, Ty::Decimal) => lhs,
            (Ty::Decimal, Ty::Int) => rhs,
            (Ty::Int, Ty::BigInt) => {
                self.report_int_mixed_with_big_int(lhs);
                return true;
            }
            (Ty::BigInt, Ty::Int) => {
                self.report_int_mixed_with_big_int(rhs);
                return true;
            }
            _ => return false,
        };
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                "type mismatch: expected `Decimal`, found `Int`",
                int_operand.span(),
            )
            .with_expected_found("Decimal", "Int")
            .with_help(format!(
                "`Int` and `Decimal` do not mix: {}",
                int_to_decimal_help(int_operand)
            )),
        );
        true
    }

    /// `Int` and `BigInt` in one operation, reported at the `Int` operand.
    fn report_int_mixed_with_big_int(&mut self, int_operand: &Expr) {
        let converted = expr_text(int_operand).unwrap_or_else(|| "...".to_string());
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                "type mismatch: expected `BigInt`, found `Int`",
                int_operand.span(),
            )
            .with_expected_found("BigInt", "Int")
            .with_help(format!(
                "`Int` and `BigInt` do not mix: convert the `Int` with `BigInt.from_int({converted})`"
            )),
        );
    }

    fn instantiate(&mut self, ty: &Ty, mapping: &HashMap<String, Ty>) -> Ty {
        match ty {
            Ty::Param(name) => mapping
                .get(name)
                .cloned()
                .unwrap_or_else(|| Ty::Param(name.clone())),
            Ty::List(t) => Ty::List(Box::new(self.instantiate(t, mapping))),
            Ty::Option(t) => Ty::Option(Box::new(self.instantiate(t, mapping))),
            Ty::Map(k, v) => Ty::Map(
                Box::new(self.instantiate(k, mapping)),
                Box::new(self.instantiate(v, mapping)),
            ),
            Ty::Result(ok, err) => Ty::Result(
                Box::new(self.instantiate(ok, mapping)),
                Box::new(self.instantiate(err, mapping)),
            ),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.instantiate(t, mapping)).collect()),
            Ty::Struct { name, args } => Ty::Struct {
                name: name.clone(),
                args: args.iter().map(|t| self.instantiate(t, mapping)).collect(),
            },
            Ty::Enum { name, args } => Ty::Enum {
                name: name.clone(),
                args: args.iter().map(|t| self.instantiate(t, mapping)).collect(),
            },
            Ty::Interface { name, args } => Ty::Interface {
                name: name.clone(),
                args: args.iter().map(|t| self.instantiate(t, mapping)).collect(),
            },
            Ty::Fn { params, ret, caps } => Ty::Fn {
                params: params
                    .iter()
                    .map(|t| self.instantiate(t, mapping))
                    .collect(),
                ret: Box::new(self.instantiate(ret, mapping)),
                caps: caps.clone(),
            },
            other => other.clone(),
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define_local(&mut self, name: String, ty: Ty, mutable: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(
                name,
                LocalBinding {
                    ty,
                    mutable,
                    tracked: None,
                    constant: None,
                    parameter: false,
                },
            );
        }
    }

    /// A parameter cannot take the name of a `const` where a `let` cannot:
    /// an upper-case one, which inside the body would mean two things.
    fn report_parameter_named_like_a_const(&mut self, name: &str, ty: Option<&Ty>, span: Span) {
        if !name.starts_with(|c: char| c.is_uppercase()) {
            return;
        }
        let module = self.module_of(span);
        let is_const = self.env.consts.contains_key(name)
            || self.env.consts.iter().any(|(internal, info)| {
                rsc_diagnostics::display_name(internal) == name
                    && self.module_of(info.span) == module
            });
        if !is_const {
            return;
        }
        let lower = lower_case_name(name);
        let suggestion = match ty {
            Some(ty) => format!("{lower}: {}", ty.display()),
            None => lower,
        };
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!("`{name}` is a `const`, so the parameter `{name}` cannot bind it"),
                span,
            )
            .with_help(format!("pick another name, as in `{suggestion}`")),
        );
    }

    fn define_parameter(&mut self, name: String, ty: Ty) {
        self.define_local(name.clone(), ty, false);
        if let Some(binding) = self
            .scopes
            .last_mut()
            .and_then(|scope| scope.get_mut(&name))
        {
            binding.parameter = true;
        }
    }

    /// Defines a name that is followed to see whether it is read or changed.
    fn define_tracked(
        &mut self,
        name: String,
        ty: Ty,
        mutable: bool,
        span: Span,
        kind: TrackedKind,
    ) {
        let id = self.tracked.len();
        self.tracked.push(TrackedBinding {
            name: name.clone(),
            span,
            kind,
            read: false,
            changed: false,
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(
                name,
                LocalBinding {
                    ty,
                    mutable,
                    tracked: Some(id),
                    constant: None,
                    parameter: false,
                },
            );
        }
    }

    fn tracked_id_of(&self, name: &str) -> Option<usize> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .and_then(|binding| binding.tracked)
    }

    fn mark_read(&mut self, name: &str) {
        if let Some(id) = self.tracked_id_of(name) {
            self.tracked[id].read = true;
        }
    }

    fn mark_changed(&mut self, name: &str) {
        if let Some(id) = self.tracked_id_of(name) {
            self.tracked[id].changed = true;
        }
    }

    /// Reports what the code checked since `tracked_before` binds without needing it: a name
    /// that is never read, a `var` that is never changed. Only a unit that had no other error
    /// is looked at, because a part skipped after an error would count as unread.
    fn report_bindings_without_use(&mut self, tracked_before: usize, diagnostics_before: usize) {
        let found = self.tracked.split_off(tracked_before);
        if self.diagnostics.len() != diagnostics_before || self.skipped_part {
            return;
        }
        for binding in found {
            let name = &binding.name;
            match binding.kind {
                TrackedKind::Pattern if !binding.read => self.warnings.push(
                    Diagnostic::warning(format!("`{name}` is bound but never read"), binding.span)
                        .with_help(format!("write `_` instead of `{name}`"))
                        .with_fix(binding.span, "_"),
                ),
                TrackedKind::ShorthandField if !binding.read => self.warnings.push(
                    Diagnostic::warning(format!("`{name}` is bound but never read"), binding.span)
                        .with_help(format!(
                            "leave `{name}` out of the pattern: a struct pattern need not name every field"
                        )),
                ),
                TrackedKind::Var if !binding.changed => self.warnings.push(
                    Diagnostic::warning(format!("`{name}` is never changed"), binding.span)
                        .with_help(format!(
                            "write `let {name} = ...` instead of `var {name} = ...`"
                        ))
                        .with_fix(
                            Span::new(binding.span.file_id, binding.span.start, binding.span.start + 3),
                            "let",
                        ),
                ),
                _ => {}
            }
        }
    }

    fn lookup_local(&self, name: &str) -> Option<LocalBinding> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b.clone());
            }
        }
        None
    }

    fn belongs_outside_current_closure(&self, name: &str) -> bool {
        let Some(&floor) = self.closure_scope_floors.last() else {
            return false;
        };
        self.scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
            .is_some_and(|depth| depth < floor)
    }

    /// A call of a function named `map` or `filter` that takes a list and a
    /// function: `for` is the usual way to change a list.
    fn advise_for_instead_of_a_list_function(
        &mut self,
        fn_info: &FnInfo,
        args: &[CallArg],
        span: Span,
    ) {
        let name = rsc_diagnostics::display_name(&fn_info.name);
        if !is_list_function_name(name)
            || !fn_info
                .params
                .iter()
                .any(|param| matches!(param.ty, Ty::List(_)))
            || !fn_info
                .params
                .iter()
                .any(|param| matches!(param.ty, Ty::Fn { .. }))
        {
            return;
        }
        let argument_of = |wanted: fn(&Ty) -> bool| {
            fn_info
                .params
                .iter()
                .enumerate()
                .find(|(_, param)| wanted(&param.ty))
                .and_then(|(index, _)| args.get(index).map(|arg| &arg.value))
        };
        let items = argument_of(|ty| matches!(ty, Ty::List(_)))
            .and_then(expr_text)
            .unwrap_or_else(|| "items".to_string());
        let change = argument_of(|ty| matches!(ty, Ty::Fn { .. }));
        let (variable, body) = match change {
            Some(Expr::Closure { params, body, .. }) => (
                params
                    .first()
                    .map_or_else(|| "x".to_string(), |param| param.name.clone()),
                body.tail
                    .as_deref()
                    .filter(|_| body.stmts.is_empty())
                    .and_then(simple_expression_text),
            ),
            Some(Expr::Ident(function, _)) => ("x".to_string(), Some(format!("{function}(x)"))),
            _ => ("x".to_string(), None),
        };
        let rewrite = if name == "filter" {
            format!(
                "for {variable} in {items} {{ if !({}) {{ continue }} {variable} }}",
                body.unwrap_or_else(|| "cond".to_string())
            )
        } else {
            format!(
                "for {variable} in {items} {{ {} }}",
                body.unwrap_or_else(|| "body".to_string())
            )
        };
        self.warnings.push(
            Diagnostic::warning(LIST_FUNCTION_MESSAGE, span)
                .with_help(format!("write `{rewrite}` instead of calling `{name}`")),
        );
    }

    /// The definition of a function named `map` or `filter` whose first
    /// parameter is a list and that takes a function.
    fn advise_for_instead_of_defining_a_list_function(&mut self, decl: &FnDecl, info: &FnInfo) {
        let name = rsc_diagnostics::display_name(&info.name);
        if !is_list_function_name(name)
            || !matches!(
                info.params.first().map(|param| &param.ty),
                Some(Ty::List(_))
            )
            || !info
                .params
                .iter()
                .any(|param| matches!(param.ty, Ty::Fn { .. }))
        {
            return;
        }
        self.warnings.push(
            Diagnostic::warning(LIST_FUNCTION_MESSAGE, decl.sig.span).with_help(format!(
                "leave `{name}` out and let the caller write `for x in items {{ body }}` (`for x in items {{ if !(cond) {{ continue }} x }}` to keep some elements)"
            )),
        );
    }

    fn report_closure_mutation(&mut self, name: &str, span: Span) {
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!(
                    "closure cannot change `{name}`, which belongs to the enclosing function; closures capture values"
                ),
                span,
            )
            .with_help(format!(
                "return the new value from the closure and assign it outside: `let next = fn(value) {{ value + 1 }}` then `{name} = next({name})`"
            )),
        );
    }

    /// What keeps two values of `ty` from being compared, if anything: a
    /// function or an interface value inside, however deep through structs,
    /// enums, lists, maps, options, results and tuples. This is the one rule
    /// for `==`, `!=`, map keys, `contains` and every other lookup by
    /// equality.
    fn incomparable_part(&self, ty: &Ty) -> Option<Incomparable> {
        self.incomparable_guarded(ty, &mut BTreeSet::new())
    }

    fn incomparable_guarded(&self, ty: &Ty, seen: &mut BTreeSet<String>) -> Option<Incomparable> {
        match ty {
            Ty::Fn { .. } => Some(Incomparable::Function),
            // An implementer may hold a function, and which one is known
            // only when the program runs.
            Ty::Interface { name, .. } => Some(Incomparable::Interface(name.clone())),
            Ty::Param(name) => match &self.current_bounds {
                Some(bounds) if !bounds.contains_key(name) => Some(Incomparable::Function),
                _ => None,
            },
            Ty::List(inner) | Ty::Option(inner) => self.incomparable_guarded(inner, seen),
            Ty::Map(a, b) | Ty::Result(a, b) => self
                .incomparable_guarded(a, seen)
                .or_else(|| self.incomparable_guarded(b, seen)),
            Ty::Tuple(parts) => parts
                .iter()
                .find_map(|part| self.incomparable_guarded(part, seen)),
            Ty::Struct { name, args } | Ty::Enum { name, args } => {
                if let Some(part) = args
                    .iter()
                    .find_map(|arg| self.incomparable_guarded(arg, seen))
                {
                    return Some(part);
                }
                if !seen.insert(name.clone()) {
                    return None;
                }
                let type_params = match (self.env.structs.get(name), self.env.enums.get(name)) {
                    (Some(info), _) => &info.type_params,
                    (None, Some(info)) => &info.type_params,
                    (None, None) => return None,
                };
                let mapping: HashMap<String, Ty> = type_params
                    .iter()
                    .cloned()
                    .zip(args.iter().cloned())
                    .collect();
                let mut field =
                    |ty: &Ty| self.incomparable_guarded(&with_type_args(ty, &mapping), seen);
                if let Some(info) = self.env.structs.get(name) {
                    return info.fields.iter().find_map(|f| field(&f.ty));
                }
                self.env
                    .enums
                    .get(name)?
                    .variants
                    .values()
                    .find_map(|variant| match variant {
                        VariantInfo::Unit => None,
                        VariantInfo::Tuple(parts) => parts.iter().find_map(&mut field),
                        VariantInfo::Struct(fields) => fields.iter().find_map(|f| field(&f.ty)),
                    })
            }
            _ => None,
        }
    }

    /// The help for a comparison of a type that cannot be compared.
    fn incomparable_help(&self, part: &Incomparable) -> String {
        match part {
            Incomparable::Function => "compare the values the functions return".to_string(),
            Incomparable::Interface(name) => {
                let method = self.env.interfaces.get(name).and_then(|info| {
                    let mut names: Vec<&String> = info
                        .methods
                        .iter()
                        .filter(|(_, m)| m.receiver != Receiver::None && m.params.is_empty())
                        .map(|(method, _)| method)
                        .collect();
                    names.sort();
                    names.first().map(|method| method.to_string())
                });
                match method {
                    Some(method) => format!(
                        "compare what a method of `{name}` returns, as in `a.{method}() == b.{method}()`"
                    ),
                    None => format!("compare what a method of `{name}` returns"),
                }
            }
        }
    }

    /// Reports `ty` at `span` when its values cannot be compared. A type read
    /// before the fields of the structs and enums are known is reported once
    /// they are.
    fn require_comparable(&mut self, ty: &Ty, span: Span) {
        if !self.declarations_known {
            self.comparisons_to_check.push((ty.clone(), span));
            return;
        }
        let ty = self.resolve(ty);
        if let Some(param) = self.unbounded_param(&ty, Bound::Equatable) {
            self.report_unbounded_param(&param, Bound::Equatable, span);
        } else if let Some(part) = self.incomparable_part(&ty)
            && self.comparisons_reported.insert(span)
        {
            let message = match part {
                Incomparable::Function => "functions cannot be compared",
                Incomparable::Interface(_) => "interface values cannot be compared",
            };
            let help = self.incomparable_help(&part);
            self.diagnostics
                .push(Diagnostic::error("typeck", message, span).with_help(help));
        }
    }

    /// A type parameter inside `ty` that the function being checked does not
    /// bound as `bound` asks.
    fn unbounded_param(&self, ty: &Ty, bound: Bound) -> Option<String> {
        let scope = self.current_bounds.as_ref()?;
        let mut found = None;
        walk_params(ty, &mut |name| {
            let holds = match scope.get(name) {
                Some(Bound::Ordered) => true,
                Some(Bound::Equatable) => bound == Bound::Equatable,
                None => false,
            };
            if !holds && found.is_none() {
                found = Some(name.to_string());
            }
        });
        found
    }

    fn report_unbounded_param(&mut self, param: &str, bound: Bound, span: Span) {
        if !self.comparisons_reported.insert(span) {
            return;
        }
        let (message, written) = match bound {
            Bound::Equatable => (
                format!("`{param}` may not be comparable"),
                format!("write `<{param}: Equatable>`"),
            ),
            Bound::Ordered => (
                format!("`{param}` may not be ordered"),
                format!("write `<{param}: Ordered>`"),
            ),
        };
        self.diagnostics
            .push(Diagnostic::error("typeck", message, span).with_help(written));
    }

    /// Whether values of `ty` can be put in order with `<`: what `<` accepts.
    fn is_ordered(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Int
            | Ty::Float
            | Ty::Decimal
            | Ty::BigInt
            | Ty::String
            | Ty::DateTime
            | Ty::Date
            | Ty::Duration => true,
            Ty::Param(name) => match &self.current_bounds {
                Some(bounds) => bounds.get(name) == Some(&Bound::Ordered),
                None => true,
            },
            Ty::Error | Ty::Var(_) | Ty::Dynamic | Ty::Never => true,
            _ => false,
        }
    }

    /// The bounds that a call of `info` puts on what it gave the type
    /// parameters, checked once the types of the function are known.
    fn require_bounds(
        &mut self,
        info: &FnInfo,
        mapping: &HashMap<String, Ty>,
        callee: &str,
        site: BoundSite,
        span: Span,
    ) {
        for (param, bound) in &info.bounds {
            if let Some(ty) = mapping.get(param) {
                self.pending_bounds.push(PendingBound {
                    callee: callee.to_string(),
                    site,
                    param: param.clone(),
                    bound: *bound,
                    ty: ty.clone(),
                    span,
                    scope: self.current_bounds.clone(),
                });
            }
        }
    }

    fn report_pending_bounds_of_function(&mut self) {
        self.report_pending_bounds();
        self.current_bounds = None;
    }

    fn report_pending_bounds(&mut self) {
        for (returned, span) in std::mem::take(&mut self.pending_sql_rows) {
            self.check_sql_row_type(&returned, span);
        }
        for pending in std::mem::take(&mut self.pending_type_args) {
            self.record_call_type_args(pending);
        }
        for pending in std::mem::take(&mut self.pending_bounds) {
            let ty = self.resolve(&pending.ty);
            let outer = std::mem::replace(&mut self.current_bounds, pending.scope.clone());
            let unbounded = self.unbounded_param(&ty, pending.bound);
            let incomparable = self.incomparable_part(&ty);
            let holds = match pending.bound {
                Bound::Equatable => incomparable.is_none(),
                Bound::Ordered => self.is_ordered(&ty),
            };
            self.current_bounds = outer;
            if let Some(param) = unbounded {
                self.report_unbounded_param(&param, pending.bound, pending.span);
            } else if !holds && self.comparisons_reported.insert(pending.span) {
                let callee = rsc_diagnostics::display_name(&pending.callee);
                let (message, help) = match pending.bound {
                    Bound::Equatable => (
                        format!(
                            "`{callee}` needs `{}: Equatable`, and `{}` cannot be compared",
                            pending.param,
                            ty.display()
                        ),
                        self.incomparable_help(
                            incomparable.as_ref().unwrap_or(&Incomparable::Function),
                        ),
                    ),
                    Bound::Ordered => (
                        format!(
                            "`{callee}` needs `{}: Ordered`, and `{}` cannot be ordered",
                            pending.param,
                            ty.display()
                        ),
                        match pending.site {
                            BoundSite::MethodCall => "use a key that can be ordered: an `Int`, `Float`, `Decimal`, `BigInt`, `String`, `DateTime`, `Date` or `Duration`, such as a field".to_string(),
                            BoundSite::Call => format!("compare a field instead, e.g. `{callee}(a.x, b.x)`"),
                            BoundSite::Value => format!(
                                "use `{callee}` where `{}` is an `Int`, `Float`, `Decimal`, `BigInt`, `String`, `DateTime`, `Date` or `Duration`",
                                pending.param
                            ),
                        },
                    ),
                };
                self.diagnostics
                    .push(Diagnostic::error("typeck", message, pending.span).with_help(help));
            }
        }
    }

    fn lower_type_expr(&mut self, te: &TypeExpr, type_params: &[String]) -> Ty {
        match te {
            TypeExpr::Unit(_) => Ty::Unit,
            TypeExpr::Optional(inner, _) => {
                Ty::Option(Box::new(self.lower_type_expr(inner, type_params)))
            }
            TypeExpr::Tuple(elems, _) => Ty::Tuple(
                elems
                    .iter()
                    .map(|e| self.lower_type_expr(e, type_params))
                    .collect(),
            ),
            TypeExpr::Fn {
                params,
                ret,
                capabilities,
                ..
            } => Ty::Fn {
                params: params
                    .iter()
                    .map(|p| self.lower_type_expr(p, type_params))
                    .collect(),
                ret: Box::new(self.lower_type_expr(ret, type_params)),
                caps: capabilities.iter().cloned().collect(),
            },
            TypeExpr::Named { name, args, span } => {
                if type_params.contains(name) && args.is_empty() {
                    return Ty::Param(name.clone());
                }
                let lowered_args: Vec<Ty> = args
                    .iter()
                    .map(|a| self.lower_type_expr(a, type_params))
                    .collect();

                match (BUILTIN_TYPE_NAMES.contains(&name.as_str()), name.as_str()) {
                    (true, "Bool") => Ty::Bool,
                    (true, "Int") => Ty::Int,
                    (true, "Float") => Ty::Float,
                    (true, "Decimal") => Ty::Decimal,
                    (true, "BigInt") => Ty::BigInt,
                    (true, "String") => Ty::String,
                    (true, "Bytes") => Ty::Bytes,
                    (true, "DateTime") => Ty::DateTime,
                    (true, "Date") => Ty::Date,
                    (true, "Duration") => Ty::Duration,
                    (true, "Zone") => Ty::Zone,
                    (true, "Html") => Ty::Html,
                    (true, "Json") => Ty::Json,
                    (true, "SqlParam") => Ty::SqlParam,
                    (true, "List") => {
                        if lowered_args.len() != 1 {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                "`List<T>` expects 1 type argument",
                                *span,
                            ));
                            Ty::List(Box::new(Ty::Error))
                        } else {
                            Ty::List(Box::new(lowered_args[0].clone()))
                        }
                    }

                    (true, "Map") => {
                        if lowered_args.len() != 2 {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                "`Map<K, V>` expects 2 type arguments",
                                *span,
                            ));
                            Ty::Map(Box::new(Ty::Error), Box::new(Ty::Error))
                        } else {
                            self.require_comparable(&lowered_args[0], args[0].span());
                            Ty::Map(
                                Box::new(lowered_args[0].clone()),
                                Box::new(lowered_args[1].clone()),
                            )
                        }
                    }
                    (true, "Result") => {
                        if lowered_args.len() != 2 {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                "`Result<T, E>` expects 2 type arguments",
                                *span,
                            ));
                            Ty::Result(Box::new(Ty::Error), Box::new(Ty::Error))
                        } else {
                            Ty::Result(
                                Box::new(lowered_args[0].clone()),
                                Box::new(lowered_args[1].clone()),
                            )
                        }
                    }
                    (_, other) => {
                        if self.env.structs.contains_key(other) {
                            Ty::Struct {
                                name: other.to_string(),
                                args: lowered_args,
                            }
                        } else if self.env.enums.contains_key(other) {
                            self.reject_optional_patch(other, &lowered_args, *span);
                            Ty::Enum {
                                name: other.to_string(),
                                args: lowered_args,
                            }
                        } else if self.env.interfaces.contains_key(other) {
                            Ty::Interface {
                                name: other.to_string(),
                                args: lowered_args,
                            }
                        } else {
                            let help = rust_type_annotation_help(other, &lowered_args)
                                .or_else(|| no_value_type_help(other))
                                .unwrap_or_else(|| {
                                    "check spelling or declare `struct` / `enum` before using it"
                                        .to_string()
                                });
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!("unknown type `{other}`"),
                                    *span,
                                )
                                .with_help(help),
                            );
                            Ty::Error
                        }
                    }
                }
            }
        }
    }

    /// `Patch<T?>`: `null` already decodes to `Patch::Null`, so a `None`
    /// inside `Set` could never come from JSON.
    fn reject_optional_patch(&mut self, name: &str, args: &[Ty], span: Span) {
        let is_patch = self
            .env
            .enums
            .get(name)
            .is_some_and(|info| is_json_patch(name, &info.variant_order));
        let [Ty::Option(inner)] = args else {
            return;
        };
        if !is_patch || !self.optional_patches_reported.insert(span) {
            return;
        }
        let inner = inner.display();
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!("`{JSON_PATCH}<{inner}?>` holds an optional type"),
                span,
            )
            .with_help(format!(
                "write `{JSON_PATCH}<{inner}>`: a `null` in the JSON is already `{JSON_PATCH}::Null`"
            )),
        );
    }

    // --- Pass 1: Collect All Top-Level Type, Capability, Function & Method Signatures ---

    /// One error for every function or type that has the name of an earlier
    /// one. Functions are one namespace; structs, enums, interfaces and
    /// capabilities share another. Without this the later definition would
    /// silently replace the earlier one.
    fn report_duplicate_definitions(&mut self, module: &Module) {
        let mut tests: HashMap<&str, Span> = HashMap::new();
        for item in &module.items {
            if let Item::Test(test) = item {
                if let Some(first) = tests.get(test.name.as_str()) {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!("a test named `{}` already exists", test.name),
                            test.span,
                        )
                        .with_related("first defined", *first)
                        .with_help("rename one of them"),
                    );
                } else {
                    tests.insert(&test.name, test.span);
                }
            }
        }
        let mut functions: HashMap<&str, (&str, Span)> = HashMap::new();
        let mut types: HashMap<&str, (&str, Span)> = HashMap::new();
        for item in &module.items {
            let (kind, name, span, seen) = match item {
                Item::Fn(f) => ("function", &f.sig.name, f.sig.span, &mut functions),
                Item::Const(c) => ("const", &c.name, c.span, &mut functions),
                Item::Struct(s) => ("type", &s.name, s.span, &mut types),
                Item::Enum(e) => ("type", &e.name, e.span, &mut types),
                Item::Interface(i) => ("interface", &i.name, i.span, &mut types),
                Item::Capability(c) => ("capability", &c.name, c.span, &mut types),
                Item::Use(_) | Item::Impl(_) | Item::FnSig(_) | Item::Test(_) => continue,
            };
            match seen.get(name.as_str()) {
                Some(&(first_kind, first)) => {
                    self.duplicate_definitions.insert(span);
                    let message = if first_kind == kind {
                        format!("{kind} `{name}` is defined twice")
                    } else {
                        let shown = rsc_diagnostics::display_name(name);
                        let [a, b] = [first_kind, kind].map(|kind| match kind {
                            "const" => "a `const`".to_string(),
                            "interface" => "an interface".to_string(),
                            other => format!("a {other}"),
                        });
                        format!("{a} and {b} are both named `{shown}`")
                    };
                    self.diagnostics.push(
                        Diagnostic::error("typeck", message, span)
                            .with_related("first defined", first)
                            .with_help(DUPLICATE_DEFINITION_HELP),
                    );
                }
                None => {
                    seen.insert(name, (kind, span));
                }
            }
        }
    }

    /// A type has one method of a name, whether the method is its own or
    /// implements an interface, and implements an interface once. Without this
    /// the later method would silently replace the earlier one.
    fn report_duplicate_methods(&mut self, module: &Module) {
        let mut methods: HashMap<(&str, &str), Option<&str>> = HashMap::new();
        let mut implemented: HashSet<(&str, &str)> = HashSet::new();
        for item in &module.items {
            let Item::Impl(imp) = item else {
                continue;
            };
            if self.is_extension_impl(imp) {
                continue;
            }
            let interface = imp.interface.as_deref();
            if let Some(name) = interface
                && !implemented.insert((name, imp.target.as_str()))
            {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{name}` is already implemented for `{}`", imp.target),
                        imp.span,
                    )
                    .with_help("write the methods in the first `impl`"),
                );
                continue;
            }
            for method in &imp.methods {
                let key = (imp.target.as_str(), method.sig.name.as_str());
                let Some(first) = methods.get(&key).copied() else {
                    methods.insert(key, interface);
                    continue;
                };
                let renamed = match (first, interface) {
                    (Some(_), Some(second)) => format!("impl {second} for {}", imp.target),
                    _ => format!("impl {}", imp.target),
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "`{}` has two methods named `{}`",
                            imp.target, method.sig.name
                        ),
                        method.sig.span,
                    )
                    .with_help(format!("rename the method in `{renamed}`")),
                );
            }
        }
    }

    /// A default is worked out where the call is written, before any
    /// parameter has a value, so it cannot read another parameter.
    fn report_defaults_naming_a_parameter(&mut self, module: &Module) {
        let mut signatures: Vec<&FnSig> = Vec::new();
        for item in &module.items {
            match item {
                Item::Fn(f) => signatures.push(&f.sig),
                Item::FnSig(sig) => signatures.push(sig),
                Item::Impl(imp) => {
                    signatures.extend(imp.methods.iter().map(|method| &method.sig));
                    signatures.extend(imp.native.iter());
                }
                Item::Interface(interface) => signatures.extend(interface.methods.iter()),
                Item::Capability(capability) => signatures.extend(capability.methods.iter()),
                Item::Use(_) | Item::Struct(_) | Item::Enum(_) | Item::Const(_) | Item::Test(_) => {
                }
            }
        }
        for sig in signatures {
            for param in &sig.params {
                let Some(default) = &param.default else {
                    continue;
                };
                if sig
                    .params
                    .iter()
                    .any(|other| rsc_parser::visit::mentions(default, &other.name))
                {
                    self.defaults_naming_a_parameter.insert(default.span());
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            "a default value cannot use another parameter",
                            default.span(),
                        )
                        .with_help(format!(
                            "give `{}` a constant default or pass it at the call",
                            param.name
                        )),
                    );
                }
            }
        }
    }

    /// What a `pub` function, method (also of a `pub interface`) or field
    /// names in its type is seen from outside the module, so the types it
    /// names must be `pub` too.
    fn report_private_types_in_pub_signatures(&mut self, module: &Module) {
        let mut declared: HashMap<(String, &str), bool> = HashMap::new();
        for item in &module.items {
            let (name, is_pub, span) = match item {
                Item::Struct(s) => (&s.name, s.is_pub, s.span),
                Item::Enum(e) => (&e.name, e.is_pub, e.span),
                Item::Interface(i) => (&i.name, i.is_pub, i.span),
                _ => continue,
            };
            if let Some(owner) = self.importable_module_of(span) {
                declared.insert((owner, name.as_str()), is_pub);
            }
        }
        let mut found: Vec<(String, String, Span)> = Vec::new();
        let private_types = |owner: &str, types: &[&TypeExpr]| -> Vec<String> {
            let mut names = Vec::new();
            for ty in types {
                collect_named_types(ty, &mut names);
            }
            let mut private = Vec::new();
            for name in names {
                if declared.get(&(owner.to_string(), name.as_str())) == Some(&false)
                    && !private.contains(&name)
                {
                    private.push(name);
                }
            }
            private
        };
        for item in &module.items {
            match item {
                Item::Fn(f) if f.sig.is_pub => {
                    if let Some(owner) = self.importable_module_of(f.sig.span) {
                        for name in private_types(&owner, &signature_types(&f.sig)) {
                            found.push((f.sig.name.clone(), name, f.sig.span));
                        }
                    }
                }
                Item::Interface(i) if i.is_pub => {
                    for method in &i.methods {
                        if let Some(owner) = self.importable_module_of(method.span) {
                            for name in private_types(&owner, &signature_types(method)) {
                                found.push((method.name.clone(), name, method.span));
                            }
                        }
                    }
                }
                Item::Const(c) if c.is_pub => {
                    if let Some(owner) = self.importable_module_of(c.span) {
                        for name in private_types(&owner, &[&c.ty]) {
                            found.push((c.name.clone(), name, c.span));
                        }
                    }
                }
                Item::Impl(imp) if imp.interface.is_none() => {
                    let target_is_private =
                        self.importable_module_of(imp.span).is_some_and(|owner| {
                            declared.get(&(owner, imp.target.as_str())) == Some(&false)
                        });
                    if target_is_private {
                        continue;
                    }
                    for method in imp.methods.iter().filter(|method| method.sig.is_pub) {
                        if let Some(owner) = self.importable_module_of(method.sig.span) {
                            for name in private_types(&owner, &signature_types(&method.sig)) {
                                found.push((method.sig.name.clone(), name, method.sig.span));
                            }
                        }
                    }
                }
                Item::Struct(s) if s.is_pub => {
                    for field in s.fields.iter().filter(|field| field.is_pub) {
                        if let Some(owner) = self.importable_module_of(field.span) {
                            for name in private_types(&owner, &[&field.ty]) {
                                found.push((field.name.clone(), name, field.span));
                            }
                        }
                    }
                }
                Item::Enum(e) if e.is_pub => {
                    if let Some(owner) = self.importable_module_of(e.span) {
                        let mut types: Vec<&TypeExpr> = Vec::new();
                        for variant in &e.variants {
                            match &variant.kind {
                                VariantKind::Unit => {}
                                VariantKind::Tuple(parts) => types.extend(parts.iter()),
                                VariantKind::Struct(fields) => {
                                    types.extend(fields.iter().map(|field| &field.ty));
                                }
                            }
                        }
                        for name in private_types(&owner, &types) {
                            found.push((e.name.clone(), name, e.span));
                        }
                    }
                }
                _ => {}
            }
        }
        for (item, ty, span) in found {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{item}` is `pub` but uses `{ty}`, which is private to its module"),
                    span,
                )
                .with_help(format!("add `pub` to `{ty}`")),
            );
        }
    }

    fn is_duplicate_definition(&self, item: &Item) -> bool {
        let span = match item {
            Item::Fn(f) => f.sig.span,
            Item::Struct(s) => s.span,
            Item::Enum(e) => e.span,
            Item::Interface(i) => i.span,
            Item::Capability(c) => c.span,
            Item::Const(c) => c.span,
            Item::Use(_) | Item::Impl(_) | Item::FnSig(_) | Item::Test(_) => return false,
        };
        self.duplicate_definitions.contains(&span)
    }

    /// A function without a body is what the contract of a native leaf
    /// declares; the loader gives each one its call into the library before
    /// the program is checked. One that is still here is part of a program.
    fn report_functions_without_body(&mut self, module: &Module) {
        for item in &module.items {
            if let Item::FnSig(sig) = item {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("function `{}` has no body", sig.name),
                        sig.span,
                    )
                    .with_help(
                        "write the body in `{ ... }` after the signature; only the contract of a native leaf declares a function without one",
                    ),
                );
            }
        }
    }

    fn collect_declarations(&mut self, module: &Module) {
        self.pure_functions = pure_functions(module);
        self.report_duplicate_definitions(module);
        self.report_duplicate_methods(module);
        self.report_defaults_naming_a_parameter(module);
        self.report_private_types_in_pub_signatures(module);
        self.report_functions_without_body(module);

        // First register struct & enum names so recursive/cross-referencing fields resolve cleanly
        for item in &module.items {
            if self.is_duplicate_definition(item) {
                continue;
            }
            match item {
                Item::Struct(s) => {
                    if let Some(module) = self.module_of(s.span) {
                        self.struct_modules.insert(s.name.clone(), module);
                    }
                    self.env.structs.insert(
                        s.name.clone(),
                        StructInfo {
                            name: s.name.clone(),
                            type_params: s.type_params.clone(),
                            fields: Vec::new(),
                        },
                    );
                }
                Item::Enum(e) => {
                    self.env.enums.insert(
                        e.name.clone(),
                        EnumInfo {
                            name: e.name.clone(),
                            type_params: e.type_params.clone(),
                            variants: BTreeMap::new(),
                            variant_order: Vec::new(),
                        },
                    );
                }
                Item::Interface(iface) => {
                    self.env.interfaces.insert(
                        iface.name.clone(),
                        InterfaceInfo {
                            name: iface.name.clone(),
                            type_params: iface.type_params.clone(),
                            methods: BTreeMap::new(),
                        },
                    );
                }
                _ => {}
            }
        }

        // Populate struct fields & enum variants
        for item in &module.items {
            if self.is_duplicate_definition(item) {
                continue;
            }
            match item {
                Item::Struct(s) => {
                    let fields: Vec<FieldInfo> = s
                        .fields
                        .iter()
                        .map(|f| FieldInfo {
                            name: f.name.clone(),
                            is_pub: f.is_pub,
                            ty: self.lower_type_expr(&f.ty, &s.type_params),
                            has_default: f.default.is_some(),
                            default_expr: f.default.clone(),
                        })
                        .collect();
                    if let Some(info) = self.env.structs.get_mut(&s.name) {
                        info.fields = fields;
                    }
                }
                Item::Enum(e) => {
                    let mut variants = BTreeMap::new();
                    let mut order = Vec::new();
                    for v in &e.variants {
                        order.push(v.name.clone());
                        let v_info = match &v.kind {
                            VariantKind::Unit => VariantInfo::Unit,
                            VariantKind::Tuple(tys) => VariantInfo::Tuple(
                                tys.iter()
                                    .map(|t| self.lower_type_expr(t, &e.type_params))
                                    .collect(),
                            ),
                            VariantKind::Struct(fs) => VariantInfo::Struct(
                                fs.iter()
                                    .map(|f| FieldInfo {
                                        name: f.name.clone(),
                                        is_pub: true,
                                        ty: self.lower_type_expr(&f.ty, &e.type_params),
                                        has_default: f.default.is_some(),
                                        default_expr: f.default.clone(),
                                    })
                                    .collect(),
                            ),
                        };
                        variants.insert(v.name.clone(), v_info);
                    }
                    if let Some(info) = self.env.enums.get_mut(&e.name) {
                        info.variants = variants;
                        info.variant_order = order;
                    }
                }
                _ => {}
            }
        }

        // Populate capabilities, functions, and impl methods
        for item in &module.items {
            if self.is_duplicate_definition(item) {
                continue;
            }
            match item {
                Item::Capability(cap) => {
                    // A capability under an internal name is the native side
                    // of the plain functions of a leaf module, which are pure.
                    // Every method of a capability a program can name has its
                    // effect, whether or not the declaration repeats it.
                    let is_function_table = cap.name.contains(MODULE_SEPARATOR);
                    let mut methods = HashMap::new();
                    for m in &cap.methods {
                        let mut fn_info = self.lower_fn_sig(m, &[], &[]);
                        if !is_function_table {
                            fn_info.caps.insert(cap.name.clone());
                        }
                        // The functions of a standard module are called
                        // through it, and a message names them that way.
                        if cap.name.starts_with("std/") && cap.name.contains(MODULE_SEPARATOR) {
                            fn_info.name =
                                format!("{}::{}", rsc_diagnostics::display_name(&cap.name), m.name);
                        } else if !is_function_table && !m.requires.is_empty() {
                            fn_info.name = format!("{}.{}", cap.name, m.name);
                        }
                        methods.insert(m.name.clone(), fn_info);
                    }
                    self.env.capabilities.insert(cap.name.clone(), methods);
                }
                Item::Interface(iface) => {
                    let mut methods = BTreeMap::new();
                    for m in &iface.methods {
                        let mut fn_info = self.lower_fn_sig(m, &iface.type_params, &[]);
                        if !m.requires.is_empty() {
                            fn_info.name = format!("{}.{}", iface.name, m.name);
                        }
                        methods.insert(m.name.clone(), fn_info);
                    }
                    if let Some(info) = self.env.interfaces.get_mut(&iface.name) {
                        info.methods = methods;
                    }
                }
                Item::Fn(f) => {
                    let info = self.lower_fn_sig(&f.sig, &[], &[]);
                    self.env.functions.insert(f.sig.name.clone(), info);
                }
                Item::Const(c) => {
                    let ty = self.lower_type_expr(&c.ty, &[]);
                    self.env.consts.insert(
                        c.name.clone(),
                        ConstInfo {
                            ty,
                            value: c.value.clone(),
                            is_pub: c.is_pub,
                            span: c.span,
                        },
                    );
                }
                // Reported as a function without a body; its calls are still
                // checked against the signature, so that is the only error.
                Item::FnSig(sig) => {
                    let info = self.lower_fn_sig(sig, &[], &[]);
                    self.env.functions.entry(sig.name.clone()).or_insert(info);
                }
                Item::Impl(imp) if self.is_extension_impl(imp) => self.register_extensions(imp),
                Item::Impl(imp) => {
                    if let Some(iface_name) = &imp.interface {
                        self.env
                            .interface_impls
                            .insert((iface_name.clone(), imp.target.clone()));
                    }
                    let own = self.module_of(imp.span);
                    for m in &imp.methods {
                        let info = self.lower_fn_sig(&m.sig, &imp.type_params, &imp.bounds);
                        let key = (imp.target.clone(), m.sig.name.clone());
                        if let (None, false, Some(module)) = (&imp.interface, m.sig.is_pub, &own) {
                            self.private_methods.insert(key.clone(), module.clone());
                        }
                        self.env.methods.insert(key, info);
                    }
                }
                _ => {}
            }
        }
        self.take_conditions_of_interfaces(module);
    }

    /// A method that implements an interface method has the conditions of the
    /// interface, read by the names the interface gives the parameters: they
    /// hold for a call on the concrete type as for a call through the interface.
    fn take_conditions_of_interfaces(&mut self, module: &Module) {
        for item in &module.items {
            let Item::Impl(imp) = item else {
                continue;
            };
            let Some(iface_name) = &imp.interface else {
                continue;
            };
            for m in &imp.methods {
                let Some(declared) = self
                    .env
                    .interfaces
                    .get(iface_name)
                    .and_then(|interface| interface.methods.get(&m.sig.name))
                    .filter(|declared| !declared.requires.is_empty())
                    .cloned()
                else {
                    continue;
                };
                if let Some(info) = self
                    .env
                    .methods
                    .get_mut(&(imp.target.clone(), m.sig.name.clone()))
                    && info.params.len() == declared.params.len()
                {
                    info.name = declared.name;
                    info.requires = declared.requires;
                    info.requires_names = declared.requires_names;
                }
            }
        }
    }

    /// The module of the file of `span` when another module can import it:
    /// the root of the app is imported by nobody.
    fn importable_module_of(&self, span: Span) -> Option<String> {
        self.module_of(span).filter(|module| !module.is_empty())
    }

    /// The module of the file of `span`, `None` where the files have no
    /// modules (a single file).
    fn module_of(&self, span: Span) -> Option<String> {
        self.extension_scopes
            .files
            .get(&span.file_id)
            .map(|scope| scope.own.clone())
    }

    /// Whether the file of `span` is outside `owner`, the module that
    /// declares what it uses.
    fn is_outside(&self, owner: Option<&String>, span: Span) -> bool {
        match (owner, self.module_of(span)) {
            (Some(owner), Some(here)) => *owner != here,
            _ => false,
        }
    }

    /// Reports a field without `pub` that is used outside its module.
    fn report_private_field(&mut self, struct_name: &str, field: &FieldInfo, span: Span) {
        if field.is_pub || !self.is_outside(self.struct_modules.get(struct_name), span) {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!(
                    "field `{}` of `{struct_name}` is private to its module",
                    field.name
                ),
                span,
            )
            .with_help(format!(
                "add `pub` to the field, or use a `pub` method of `{struct_name}`"
            )),
        );
    }

    /// Reports a method without `pub` that is called outside its module.
    fn report_private_method(&mut self, type_name: &str, method: &str, span: Span) {
        let owner = self
            .private_methods
            .get(&(type_name.to_string(), method.to_string()));
        if !self.is_outside(owner, span) {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!("method `{type_name}.{method}` is private to its module"),
                span,
            )
            .with_help("add `pub` to the method"),
        );
    }

    fn lower_fn_sig(
        &mut self,
        sig: &FnSig,
        outer_type_params: &[String],
        outer_bounds: &[TypeBound],
    ) -> FnInfo {
        let mut all_tps: Vec<String> = outer_type_params.to_vec();
        for tp in &sig.type_params {
            if !all_tps.contains(tp) {
                all_tps.push(tp.clone());
            }
        }

        let params = sig
            .params
            .iter()
            .map(|p| ParamInfo {
                name: p.name.clone(),
                ty: self.lower_type_expr(&p.ty, &all_tps),
                has_default: p.default.is_some(),
                default_expr: p.default.clone(),
            })
            .collect();

        let ret = sig
            .return_type
            .as_ref()
            .map(|t| self.lower_type_expr(t, &all_tps))
            .unwrap_or(Ty::Unit);

        let requires_names = sig.params.iter().map(|p| p.name.clone()).collect();
        FnInfo {
            name: sig.name.clone(),
            type_params: all_tps,
            receiver: sig.receiver,
            params,
            ret,
            caps: sig.capabilities.iter().cloned().collect(),
            requires: sig.requires.clone(),
            requires_names,
            bounds: outer_bounds
                .iter()
                .chain(sig.bounds.iter())
                .map(|bound| (bound.param.clone(), bound.bound))
                .collect(),
        }
    }

    // --- Pass 2: Check Defaults, Function Bodies, Method Bodies, and Tests ---

    fn check_bodies(&mut self, module: &Module) {
        self.check_declared_requirements(module);
        // Check struct default expressions
        let struct_defaults: Vec<StructDefaults> = module
            .items
            .iter()
            .filter_map(|item| {
                if let Item::Struct(s) = item {
                    let info = self.env.structs.get(&s.name)?;
                    let pairs: Vec<_> = info
                        .fields
                        .iter()
                        .filter_map(|f| Some((f.ty.clone(), f.default_expr.clone()?)))
                        .collect();
                    Some((s.name.clone(), s.type_params.clone(), pairs))
                } else {
                    None
                }
            })
            .collect();

        for (s_name, _, pairs) in struct_defaults {
            self.current_fn_name = format!("{s_name}::<default>");
            self.allowed_caps.clear();
            for (expected_ty, expr) in pairs {
                self.check_expr(&expr, Some(&expected_ty));
            }
        }

        self.check_constants(module);

        for item in &module.items {
            if self.is_duplicate_definition(item) {
                continue;
            }
            match item {
                Item::Fn(f) => {
                    if let Some(info) = self.env.functions.get(&f.sig.name).cloned() {
                        if f.sig.name == "main" {
                            self.report_main_with_a_result_to_print(f, &info);
                        }
                        self.check_fn_decl(f, &info, None);
                    }
                }
                Item::Impl(imp) if self.is_extension_impl(imp) => {
                    self.check_extension_bodies(imp);
                }
                Item::Impl(imp) => {
                    let self_ty = if self.env.structs.contains_key(&imp.target) {
                        Ty::Struct {
                            name: imp.target.clone(),
                            args: imp.type_params.iter().cloned().map(Ty::Param).collect(),
                        }
                    } else if self.env.enums.contains_key(&imp.target) {
                        Ty::Enum {
                            name: imp.target.clone(),
                            args: imp.type_params.iter().cloned().map(Ty::Param).collect(),
                        }
                    } else {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!("cannot `impl` unknown type `{}`", imp.target),
                            imp.span,
                        ));
                        Ty::Error
                    };

                    if let Some(iface_name) = &imp.interface {
                        self.verify_interface_impl(imp, iface_name);
                        for m in imp.methods.iter().filter(|m| m.sig.is_pub) {
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "a method of `impl {iface_name} for {}` is as visible as `{iface_name}`",
                                        imp.target
                                    ),
                                    m.sig.span,
                                )
                                .with_help("remove `pub`"),
                            );
                        }
                    }

                    for m in &imp.methods {
                        if let Some(info) = self
                            .env
                            .methods
                            .get(&(imp.target.clone(), m.sig.name.clone()))
                            .cloned()
                        {
                            self.check_fn_decl(m, &info, Some((self_ty.clone(), m.sig.receiver)));
                        }
                    }
                }
                Item::Test(t) => {
                    self.current_fn_name = format!("test \"{}\"", t.name);
                    self.current_fn_sig_span = None;
                    self.current_fn_had_caps = false;
                    self.current_ret = Ty::Unit;
                    self.allowed_caps.clear();
                    self.in_test = true;
                    self.skipped_part = false;
                    let tracked_before = self.tracked.len();
                    let diagnostics_before = self.diagnostics.len();
                    self.push_scope();
                    let body_ty = self.check_block(&t.body, None);
                    // A test has no caller: the value of its last expression
                    // is dropped like that of a statement.
                    if let Some(tail) = &t.body.tail {
                        self.report_ignored_result(&body_ty, tail.span());
                    }
                    self.pop_scope();
                    self.in_test = false;
                    self.report_bindings_without_use(tracked_before, diagnostics_before);
                }
                _ => {}
            }
        }
    }

    /// The value of every `const`: a cycle among them is one error, a value
    /// that is not known when the program is compiled is one error, and the
    /// value is checked against the declared type.
    fn check_constants(&mut self, module: &Module) {
        let constants: Vec<&ConstDecl> = module
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Const(c) if !self.is_duplicate_definition(item) => Some(c),
                _ => None,
            })
            .collect();
        let mut reported: BTreeSet<Vec<String>> = BTreeSet::new();
        for constant in &constants {
            let mut path = vec![constant.name.clone()];
            self.find_constant_cycle(&mut path, &mut reported);
        }
        let in_cycle: BTreeSet<String> = reported.iter().flatten().cloned().collect();
        for constant in constants {
            if in_cycle.contains(&constant.name) {
                continue;
            }
            if !self.check_constant_value(&constant.value) {
                continue;
            }
            let Some(info) = self.env.consts.get(&constant.name).cloned() else {
                continue;
            };
            self.current_fn_name = format!("{}::<const>", constant.name);
            self.current_fn_sig_span = None;
            self.allowed_caps.clear();
            let before = self.diagnostics.len();
            let found = self.check_expr(&constant.value, Some(&info.ty));
            self.unify_value(&info.ty, &found, &constant.value, constant.span);
            if self.diagnostics.len() == before {
                self.report_constant_arithmetic(constant);
            }
        }
    }

    /// The value of a `const` is worked out when the program is compiled,
    /// so an operation that cannot be done is told at the `const`.
    fn report_constant_arithmetic(&mut self, constant: &ConstDecl) {
        let name = rsc_diagnostics::display_name(&constant.name);
        let fault =
            requires::arithmetic_fault(&constant.value, &|inner| self.constant_named(inner, 0));
        let (message, help) = match fault {
            Some(requires::Fault::Overflow(kind)) if kind == "an `Int`" => (
                format!("the value of `{name}` overflows {kind}"),
                "write a value that fits in an `Int`, at most 9223372036854775807",
            ),
            Some(requires::Fault::Overflow(kind)) => (
                format!("the value of `{name}` overflows {kind}"),
                "write a value with fewer digits",
            ),
            Some(requires::Fault::DivideByZero) => (
                format!("the value of `{name}` divides by zero"),
                "divide by a value other than `0`",
            ),
            Some(requires::Fault::NegativeShift) => (
                format!("the value of `{name}` shifts by a negative count"),
                "shift by zero places or more, the other way round: `>>` instead of `<<`",
            ),
            None => return,
        };
        self.diagnostics
            .push(Diagnostic::error("typeck", message, constant.span).with_help(help));
    }

    fn find_constant_cycle(
        &mut self,
        path: &mut Vec<String>,
        reported: &mut BTreeSet<Vec<String>>,
    ) {
        let Some(current) = path.last().cloned() else {
            return;
        };
        let Some(info) = self.env.consts.get(&current) else {
            return;
        };
        let mut next: Vec<String> = Vec::new();
        for name in rsc_parser::visit::identifiers(&info.value) {
            if self.env.consts.contains_key(&name) && !next.contains(&name) {
                next.push(name);
            }
        }
        let span = info.span;
        for name in next {
            if let Some(start) = path.iter().position(|seen| *seen == name) {
                let cycle: Vec<String> = path[start..].to_vec();
                let mut key = cycle.clone();
                key.sort();
                if reported.insert(key) {
                    let mut shown: Vec<String> = cycle
                        .iter()
                        .map(|n| format!("`{}`", rsc_diagnostics::display_name(n)))
                        .collect();
                    shown.push(shown[0].clone());
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!(
                                "`const`s cannot use each other in a cycle: {}",
                                shown.join(" -> ")
                            ),
                            span,
                        )
                        .with_help("give one of them a value of its own, written with literals"),
                    );
                }
                continue;
            }
            if path.len() < 64 {
                path.push(name);
                self.find_constant_cycle(path, reported);
                path.pop();
            }
        }
    }

    /// Whether `expr` is known when the program is compiled: literals,
    /// operators on constants, other `const`s, and list, map, tuple, struct
    /// and enum literals of constants. Reports the first part that is not.
    fn check_constant_value(&mut self, expr: &Expr) -> bool {
        let refused: Option<(Span, String)> = self.not_a_constant(expr);
        let Some((span, help)) = refused else {
            return true;
        };
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                "a `const` holds a value known when the program is compiled",
                span,
            )
            .with_help(help),
        );
        false
    }

    fn not_a_constant(&self, expr: &Expr) -> Option<(Span, String)> {
        let literals = "write the value out with literals, operators, other `const`s, or a list, map, tuple, struct or enum literal of them".to_string();
        match expr {
            Expr::Unit(_)
            | Expr::Int(_, _)
            | Expr::Float(_, _)
            | Expr::Decimal(_, _)
            | Expr::Bool(_, _)
            | Expr::String(_, _) => None,
            Expr::Ident(name, _) => {
                if name == "None" || self.env.consts.contains_key(name) {
                    None
                } else if self.env.functions.contains_key(name) {
                    Some((
                        expr.span(),
                        format!(
                            "a function is not a constant: call `{}` where the value is used, or write the value out",
                            rsc_diagnostics::display_name(name)
                        ),
                    ))
                } else {
                    // An unknown name is reported by the check of the value.
                    None
                }
            }
            Expr::Path(_, _) => None,
            Expr::Unary { expr: inner, .. } => self.not_a_constant(inner),
            Expr::Binary { lhs, rhs, .. } => self
                .not_a_constant(lhs)
                .or_else(|| self.not_a_constant(rhs)),
            Expr::Tuple(parts, _) | Expr::List(parts, _) => {
                parts.iter().find_map(|part| self.not_a_constant(part))
            }
            Expr::Map(entries, _) => entries.iter().find_map(|(key, value)| {
                self.not_a_constant(key)
                    .or_else(|| self.not_a_constant(value))
            }),
            Expr::StructLit { spread, fields, .. } => spread
                .as_ref()
                .and_then(|spread| self.not_a_constant(spread))
                .or_else(|| {
                    fields
                        .iter()
                        .find_map(|field| self.not_a_constant(&field.value))
                }),
            Expr::Call { callee, args, .. } => match callee.as_ref() {
                Expr::Ident(name, _)
                    if matches!(name.as_str(), "Some" | "Ok" | "Err")
                        && !self.env.functions.contains_key(name) =>
                {
                    args.iter().find_map(|arg| self.not_a_constant(&arg.value))
                }
                Expr::Path(_, _) => args.iter().find_map(|arg| self.not_a_constant(&arg.value)),
                _ => Some((
                    expr.span(),
                    "a call runs when the program runs: write the value out, or call the function where the value is used".to_string(),
                )),
            },
            Expr::MethodCall { receiver, .. } => {
                let capability = matches!(receiver.as_ref(), Expr::Ident(name, _) if self.env.capabilities.contains_key(name));
                Some((
                    expr.span(),
                    if capability {
                        "a capability acts when the program runs: call it where the value is used".to_string()
                    } else {
                        "a method call runs when the program runs: write the value out, or call the method where the value is used".to_string()
                    },
                ))
            }
            Expr::Interpolated(_, _) => Some((
                expr.span(),
                "write the text out without `${...}`".to_string(),
            )),
            _ => Some((expr.span(), literals)),
        }
    }

    fn verify_interface_impl(&mut self, imp: &ImplDecl, iface_name: &str) {
        let Some(iface_info) = self.env.interfaces.get(iface_name).cloned() else {
            self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!("unknown interface `{iface_name}` in `impl`"),
                imp.span,
            ));
            return;
        };

        let mut mapping = HashMap::new();
        for (i, tp) in iface_info.type_params.iter().enumerate() {
            let arg_ty = imp
                .interface_type_args
                .get(i)
                .map(|te| self.lower_type_expr(te, &imp.type_params))
                .unwrap_or(Ty::Error);
            mapping.insert(tp.clone(), arg_ty);
        }

        for (m_name, req_m) in &iface_info.methods {
            let Some(impl_decl_m) = imp.methods.iter().find(|m| &m.sig.name == m_name) else {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "`impl {iface_name} for {}` is missing required method `{m_name}`",
                            imp.target
                        ),
                        imp.span,
                    )
                    .with_help(format!(
                        "implement `fn {m_name}(...)` inside `impl {iface_name} for {}`",
                        imp.target
                    )),
                );
                continue;
            };

            let Some(act_m) = self
                .env
                .methods
                .get(&(imp.target.clone(), m_name.clone()))
                .cloned()
            else {
                continue;
            };

            if let Some(own) = impl_decl_m.sig.requires.first() {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "the conditions of `{m_name}` come from interface `{iface_name}`"
                        ),
                        own.span,
                    )
                    .with_help(format!(
                        "remove the `requires` line here and write it on `{m_name}` in `interface {iface_name}`: one set of conditions holds for every implementation"
                    )),
                );
            }

            if act_m.receiver != req_m.receiver {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!(
                        "method `{m_name}` receiver in `impl {iface_name} for {}` does not match interface",
                        imp.target
                    ),
                    impl_decl_m.sig.span,
                ));
            }

            if act_m.params.len() != req_m.params.len() {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!(
                        "method `{m_name}` expects {} parameter(s) from `{iface_name}`, found {}",
                        req_m.params.len(),
                        act_m.params.len()
                    ),
                    impl_decl_m.sig.span,
                ));
            } else {
                for (ap, rp) in act_m.params.iter().zip(req_m.params.iter()) {
                    let exp_p = self.instantiate(&rp.ty, &mapping);
                    self.unify(&exp_p, &ap.ty, impl_decl_m.sig.span);
                }
            }

            let exp_ret = self.instantiate(&req_m.ret, &mapping);
            self.unify(&exp_ret, &act_m.ret, impl_decl_m.sig.span);

            // Implementations may be MORE pure (subset of capabilities), never LESS pure!
            for c in &act_m.caps {
                if !req_m.caps.contains(c) {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "capability",
                            format!(
                                "`impl {iface_name} for {}` method `{m_name}` uses `!{c}`, which is not allowed by interface `{iface_name}`",
                                imp.target
                            ),
                            impl_decl_m.sig.span,
                        )
                        .with_help(format!(
                            "add `!{c}` to `fn {m_name}` in `interface {iface_name}` or remove the `!{c}` call"
                        )),
                    );
                }
            }
        }
    }

    /// What `main` returns is not printed: it prints what it has to say.
    fn report_main_with_a_result_to_print(&mut self, decl: &FnDecl, info: &FnInfo) {
        let nothing = match &info.ret {
            Ty::Unit | Ty::Error => true,
            Ty::Result(ok, _) => matches!(ok.as_ref(), Ty::Unit | Ty::Error),
            _ => false,
        };
        let Some(written) = &decl.sig.return_type else {
            return;
        };
        if nothing {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                "`main` has no result to print: it returns nothing, or a `Result<(), E>`",
                written.span(),
            )
            .with_help(format!(
                "write `println(\"${{...}}\")` in `main` and remove its result type `{}`",
                info.ret.display()
            )),
        );
    }

    /// The `requires` lines of a signature, with its parameters in scope: a
    /// condition is a `Bool` made of the parameters, literals, operators,
    /// fields and `len()`.
    fn check_requirements(&mut self, sig: &FnSig) {
        let mut parameters: Vec<String> = sig.params.iter().map(|p| p.name.clone()).collect();
        if sig.receiver != Receiver::None {
            parameters.push("self".to_string());
        }
        let defaults: HashMap<String, (requires::Const, Span)> = sig
            .params
            .iter()
            .filter_map(|param| {
                let default = param.default.as_ref()?;
                Some((
                    param.name.clone(),
                    (self.constant_of_default(default)?, default.span()),
                ))
            })
            .collect();
        let is_const = |name: &str| self.env.consts.contains_key(name);
        let refusals: Vec<Option<requires::NotAllowed>> = sig
            .requires
            .iter()
            .map(|requirement| {
                requires::not_allowed(&requirement.condition, &parameters, &is_const, &sig.name)
            })
            .collect();
        for (requirement, refused) in sig.requires.iter().zip(refusals) {
            if let Some(refused) = refused {
                self.diagnostics.push(
                    Diagnostic::error("typeck", refused.message, refused.span)
                        .with_help(requires::CONDITION_HELP),
                );
                continue;
            }
            let consts = self.consts_read(&requirement.condition, &parameters);
            if requires::divides_by_zero(&requirement.condition, &consts) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        "division by zero in `requires`",
                        requirement.condition.span(),
                    )
                    .with_help("the divisor of the condition is always `0`: divide by a parameter or a non-zero number"),
                );
                continue;
            }
            let mut read = Vec::new();
            requires::parameters_read(&requirement.condition, &mut read);
            let bound: Option<HashMap<String, requires::Const>> = read
                .iter()
                .map(|name| {
                    let value = match defaults.get(name) {
                        Some((value, _)) => value.clone(),
                        None => consts.get(name)?.clone(),
                    };
                    Some((name.clone(), value))
                })
                .collect();
            let first_default = read.iter().find(|name| defaults.contains_key(*name));
            if let Some(bound) = bound
                && requires::evaluate(&requirement.condition, &bound)
                    == Some(requires::Const::Bool(false))
                && let Some((broken, (_, span))) =
                    first_default.and_then(|name| Some((name, defaults.get(name)?)))
            {
                let broken = broken.clone();
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("the default of `{broken}` breaks `{}`", requirement.text),
                        *span,
                    )
                    .with_help(requirement.message.clone()),
                );
            }
            let found = self.check_expr(&requirement.condition, Some(&Ty::Bool));
            let found = self.resolve(&found);
            if !matches!(found, Ty::Bool | Ty::Error) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "a `requires` condition is a `Bool`, found `{}`",
                            found.display()
                        ),
                        requirement.condition.span(),
                    )
                    .with_help("compare with `==`, `!=`, `<`, `<=`, `>` or `>=`"),
                );
            }
        }
    }

    /// A method a module adds to a built-in type and the VM provides has no
    /// body to check its `requires` lines in: they are checked here, against
    /// its parameters.
    fn check_native_requirements(&mut self, sig: &FnSig, info: &FnInfo, self_ty: Ty) {
        if sig.requires.is_empty() {
            return;
        }
        self.push_scope();
        self.define_local("self".into(), self_ty, false);
        for p in &info.params {
            self.define_parameter(p.name.clone(), p.ty.clone());
        }
        self.check_requirements(sig);
        self.pop_scope();
    }

    /// The value of an expression that is a constant at this point: a
    /// literal, an operator on constants, or a `let` of a constant.
    fn constant_of_argument(&self, expr: &Expr) -> Option<requires::Const> {
        requires::constant_with(expr, &|name| match self.lookup_local(name) {
            Some(binding) => binding.constant,
            None => self.constant_named(name, 0),
        })
    }

    /// The value of the `const` `name`, where it can be worked out.
    fn constant_named(&self, name: &str, depth: usize) -> Option<requires::Const> {
        if depth > 32 {
            return None;
        }
        let info = self.env.consts.get(name)?;
        requires::constant_with(&info.value, &|inner| self.constant_named(inner, depth + 1))
    }

    /// The values of the `const`s a condition reads, by name; a parameter
    /// is never one.
    fn consts_read(
        &self,
        condition: &Expr,
        parameters: &[String],
    ) -> HashMap<String, requires::Const> {
        let mut read = Vec::new();
        requires::parameters_read(condition, &mut read);
        read.into_iter()
            .filter(|name| !parameters.contains(name))
            .filter_map(|name| {
                let value = self.constant_named(&name, 0)?;
                Some((name, value))
            })
            .collect()
    }

    /// The value of a default that is a constant.
    fn constant_of_default(&self, expr: &Expr) -> Option<requires::Const> {
        requires::constant_with(expr, &|name| self.constant_named(name, 0))
    }

    /// A call whose arguments are constants and break a `requires` line is
    /// an error: the call can only fail.
    fn check_call_requirements(
        &mut self,
        info: &FnInfo,
        receiver: Option<&Expr>,
        args: &[CallArg],
        span: Span,
    ) {
        if info.requires.is_empty() {
            return;
        }
        let mut given: HashMap<String, requires::Const> = HashMap::new();
        let mut explicit: HashSet<String> = HashSet::new();
        if let Some(constant) = receiver.and_then(|receiver| self.constant_of_argument(receiver)) {
            given.insert("self".to_string(), constant);
            explicit.insert("self".to_string());
        }
        for (name, arg) in info.requires_names.iter().zip(args) {
            explicit.insert(name.clone());
            if let Some(constant) = self.constant_of_argument(&arg.value) {
                given.insert(name.clone(), constant);
            }
        }
        for (param, name) in info.params.iter().zip(&info.requires_names) {
            if !given.contains_key(name)
                && let Some(constant) = param
                    .default_expr
                    .as_ref()
                    .and_then(|default| self.constant_of_default(default))
            {
                given.insert(name.clone(), constant);
            }
        }
        let mut parameters = info.requires_names.clone();
        parameters.push("self".to_string());
        for requirement in &info.requires {
            let mut read = Vec::new();
            requires::parameters_read(&requirement.condition, &mut read);
            let consts = self.consts_read(&requirement.condition, &parameters);
            let bound: Option<HashMap<String, requires::Const>> = read
                .iter()
                .map(|name| {
                    let value = given.get(name).or_else(|| consts.get(name))?.clone();
                    Some((name.clone(), value))
                })
                .collect();
            let Some(bound) = bound else {
                continue;
            };
            if requires::divides_by_zero(&requirement.condition, &bound) {
                self.diagnostics.push(
                    Diagnostic::error("typeck", "division by zero in `requires`", span).with_help(
                        format!(
                            "`{}` requires `{}`, which divides by zero with these arguments",
                            info.name, requirement.text
                        ),
                    ),
                );
                continue;
            }
            let parameters_read: Vec<&String> = read
                .iter()
                .filter(|name| !consts.contains_key(*name))
                .collect();
            let only_defaults = !parameters_read.is_empty()
                && parameters_read.iter().all(|name| !explicit.contains(*name));
            if only_defaults {
                continue;
            }
            if requires::evaluate(&requirement.condition, &bound)
                == Some(requires::Const::Bool(false))
            {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{}` requires `{}`", info.name, requirement.text),
                        span,
                    )
                    .with_help(requirement.message.clone()),
                );
            }
        }
    }

    /// The `requires` lines on the methods of a capability and of an
    /// interface, checked like those of a function with the parameters in
    /// scope. The conditions are what every code that answers the call must
    /// be given.
    fn check_declared_requirements(&mut self, module: &Module) {
        for item in &module.items {
            let (name, methods, self_ty) = match item {
                Item::Capability(decl) => (&decl.name, &decl.methods, Ty::Dynamic),
                Item::Interface(decl) => (
                    &decl.name,
                    &decl.methods,
                    Ty::Interface {
                        name: decl.name.clone(),
                        args: decl.type_params.iter().cloned().map(Ty::Param).collect(),
                    },
                ),
                _ => continue,
            };
            for sig in methods {
                if sig.requires.is_empty() {
                    continue;
                }
                let info = match item {
                    Item::Capability(_) => self
                        .env
                        .capabilities
                        .get(name)
                        .and_then(|all| all.get(&sig.name)),
                    _ => self
                        .env
                        .interfaces
                        .get(name)
                        .and_then(|interface| interface.methods.get(&sig.name)),
                };
                if let Some(info) = info.cloned() {
                    self.check_native_requirements(sig, &info, self_ty.clone());
                }
            }
        }
    }

    fn check_fn_decl(&mut self, decl: &FnDecl, info: &FnInfo, receiver: Option<(Ty, Receiver)>) {
        self.current_fn_name = info.name.clone();
        self.current_bounds = Some(info.bounds.iter().cloned().collect());
        self.current_fn_sig_span = Some(decl.sig.span);
        self.current_fn_had_caps = !decl.sig.capabilities.is_empty();
        self.current_ret = info.ret.clone();
        self.allowed_caps = info.caps.clone();
        self.in_test = false;
        self.used_fn_caps.clear();
        self.skipped_part = false;
        let tracked_before = self.tracked.len();
        let diagnostics_before = self.diagnostics.len();
        self.advise_for_instead_of_defining_a_list_function(decl, info);

        self.push_scope();
        if let Some((self_ty, recv)) = receiver {
            match recv {
                Receiver::SelfVal => self.define_local("self".into(), self_ty, false),
                Receiver::MutSelf => self.define_local("self".into(), self_ty, true),
                Receiver::None => {}
            }
        }

        for p in &info.params {
            if let Some(def_expr) = &p.default_expr
                && !self.defaults_naming_a_parameter.contains(&def_expr.span())
            {
                self.check_expr(def_expr, Some(&p.ty));
            }
        }
        for (p, written) in info.params.iter().zip(&decl.sig.params) {
            self.report_parameter_named_like_a_const(&p.name, Some(&p.ty), written.span);
            self.define_parameter(p.name.clone(), p.ty.clone());
        }

        self.check_requirements(&decl.sig);

        let body_ty = self.check_block(&decl.body, Some(&info.ret));
        let expected_ret = info.ret.clone();
        let returned_at = decl
            .body
            .tail
            .as_ref()
            .map_or(decl.body.span, |tail| tail.span());
        self.unify(&expected_ret, &body_ty, returned_at);
        self.pop_scope();
        self.report_pending_bounds_of_function();

        if self.diagnostics.len() == diagnostics_before && !self.skipped_part {
            for effect in &decl.sig.capabilities {
                if !self.used_fn_caps.contains(effect) && self.env.capabilities.contains_key(effect)
                {
                    self.warnings.push(
                        Diagnostic::warning(
                            format!("`!{effect}` is declared but never used"),
                            decl.sig.span,
                        )
                        .with_help(format!(
                            "remove `!{effect}` from the signature of `{}`",
                            info.name
                        )),
                    );
                }
            }
        }
        self.report_bindings_without_use(tracked_before, diagnostics_before);
    }

    fn require_capability(&mut self, cap: &str, span: Span) {
        if self.mocked_caps.iter().any(|m| m == cap) {
            return;
        }
        if self.closure_cap_collector.is_none() {
            self.used_fn_caps.insert(cap.to_string());
        }
        if let Some((explicit_opt, used)) = &mut self.closure_cap_collector {
            used.insert(cap.to_string());
            if let Some(explicit) = explicit_opt
                && !explicit.contains(cap)
            {
                self.diagnostics.push(
                        Diagnostic::error(
                            "capability",
                            format!(
                                "closure uses capability `{cap}`, which is not listed in its `!` annotation"
                            ),
                            span,
                        )
                        .with_help(format!("add `{cap}` to the closure's `!` capability list or omit `!` to infer capabilities automatically")),
                    );
            }
            return;
        }
        if self.allowed_caps.contains(cap) {
            return;
        }
        let fn_name = &self.current_fn_name;
        let (message, help) = if self.in_test {
            (
                format!("a test cannot declare `!{cap}`, so it cannot call `{cap}` as it is"),
                format!(
                    "tests have no effects in their signature: wrap the call in `mock {cap} {{ ... }} in {{ ... }}`"
                ),
            )
        } else if fn_name.ends_with("::<default>") {
            (
                format!("a default value cannot use capability `{cap}`"),
                "a default value is computed without effects: write the field or parameter at the call, or compute the value in a function that declares the effect"
                    .to_string(),
            )
        } else {
            (
                format!(
                    "function `{fn_name}` uses capability `{cap}`, which requires `!{cap}` in its signature"
                ),
                format!(
                    "add `!{cap}` to `{fn_name}`'s signature or wrap the call in `mock {cap} {{ ... }} in {{ ... }}`"
                ),
            )
        };
        let mut diag = Diagnostic::error("capability", message, span).with_help(help);

        if !self.in_test
            && let Some(sig_span) = self.current_fn_sig_span
        {
            let insert_at = Span::new(sig_span.file_id, sig_span.end, sig_span.end);
            let text = if self.current_fn_had_caps {
                format!(", !{cap}")
            } else {
                format!(" !{cap}")
            };
            diag = diag.with_fix(insert_at, text);
            // Record capability so repeated calls to the same capability in one fn emit one fix
            self.allowed_caps.insert(cap.to_string());
        }

        self.diagnostics.push(diag);
    }

    fn check_block(&mut self, block: &Block, expected: Option<&Ty>) -> Ty {
        // Special-case empty `{}` when expected is `Map<K, V>`!
        if block.stmts.is_empty()
            && block.tail.is_none()
            && let Some(exp) = expected
        {
            let resolved = self.resolve(exp);
            if matches!(resolved, Ty::Map(_, _)) {
                return resolved;
            }
        }

        self.push_scope();
        let mut diverged = false;

        for stmt in &block.stmts {
            let st_ty = self.check_stmt(stmt);
            if st_ty == Ty::Never {
                diverged = true;
            }
            if let Stmt::Expr(expr) = stmt {
                self.report_ignored_result(&st_ty, expr.span());
                self.report_unused_value(expr, &st_ty);
            }
        }

        let result = if let Some(tail) = &block.tail {
            self.check_expr(tail, expected)
        } else if diverged {
            Ty::Never
        } else {
            Ty::Unit
        };

        self.pop_scope();
        result
    }

    fn report_ignored_result(&mut self, ty: &Ty, span: Span) {
        let resolved = self.resolve(ty);
        if let Ty::Result(_, _) = resolved {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("the `{}` of this expression is ignored", resolved.display()),
                    span,
                )
                .with_help(
                    "handle the failure: add `?` to pass it on, `match` on `Ok(...)` and `Err(...)`, or drop it on purpose with `let _ = ...`",
                ),
            );
        }
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Ty {
        match stmt {
            Stmt::Let {
                pattern,
                ty,
                value,
                else_block,
                span,
            } => {
                let annotated_ty = ty.as_ref().map(|t| self.lower_type_expr(t, &[]));
                let val_ty = self.check_expr(value, annotated_ty.as_ref());
                if let Some(ann) = &annotated_ty {
                    self.unify_value(ann, &val_ty, value, *span);
                }
                let final_ty = annotated_ty.unwrap_or(val_ty);

                if let Some(eb) = else_block {
                    let eb_ty = self.check_block(eb, Some(&Ty::Never));
                    if self.resolve(&eb_ty) != Ty::Never {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "`let ... else` block must diverge (`return`, `break`, or `continue`)",
                                eb.span,
                            )
                            .with_help("add `return ...` inside the `else { ... }` block"),
                        );
                    }
                    self.report_struct_pattern(pattern, expr_text(value));
                    self.bind_pattern(pattern, &final_ty, false);
                } else if self.report_upper_case_binding(pattern, &final_ty, Some(expr_text(value)))
                {
                } else {
                    if self.is_refutable_pattern(pattern, &final_ty) {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "refutable pattern in `let` binding requires an `else` block",
                                pattern.span(),
                            )
                            .with_help("write `let Pattern = expr else { return ... }`"),
                        );
                    }
                    self.report_struct_pattern(pattern, expr_text(value));
                    let constant = self.constant_of_argument(value);
                    self.bind_pattern(pattern, &final_ty, false);
                    if let (Pattern::Ident(name, _), Some(constant)) = (pattern, constant)
                        && let Some(binding) =
                            self.scopes.last_mut().and_then(|scope| scope.get_mut(name))
                    {
                        binding.constant = Some(constant);
                    }
                }
                Ty::Unit
            }
            Stmt::Var {
                name,
                ty,
                value,
                span,
            } => {
                let annotated_ty = ty.as_ref().map(|t| self.lower_type_expr(t, &[]));
                let val_ty = self.check_expr(value, annotated_ty.as_ref());
                if let Some(ann) = &annotated_ty {
                    self.unify_value(ann, &val_ty, value, *span);
                }
                let final_ty = annotated_ty.unwrap_or(val_ty);
                self.define_tracked(name.clone(), final_ty, true, *span, TrackedKind::Var);
                Ty::Unit
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => {
                self.check_mutable_lvalue(target);
                if has_optional_chain(target) {
                    self.check_expr(value, None);
                    return Ty::Unit;
                }
                if *op == AssignOp::Assign {
                    self.report_variable_rebuilt_from_itself(target, value, *span);
                }
                if let Expr::Index { base, index, .. } = target
                    && *op != AssignOp::Assign
                {
                    let base_ty = self.check_place(base);
                    let element = match self.resolve(&base_ty) {
                        Ty::Map(key, element) => {
                            let idx_ty = self.check_expr(index, Some(&key));
                            self.require_comparable(&idx_ty, index.span());
                            Some((*element, "key is missing"))
                        }
                        Ty::List(element) => {
                            self.check_expr(index, Some(&Ty::Int));
                            Some((*element, "index is past the end"))
                        }
                        _ => None,
                    };
                    self.check_expr(value, None);
                    if let Some((element, when_none)) = element {
                        let symbol = op.operator().map_or("", BinOp::symbol);
                        let start = match self.resolve(&element) {
                            Ty::Int => "0",
                            Ty::Float => "0.0",
                            Ty::Decimal => "0d",
                            Ty::String => "\"\"",
                            _ => "start",
                        };
                        let place = expr_text(target).unwrap_or_else(|| "items[i]".to_string());
                        let operand = expr_text(value).unwrap_or_else(|| "...".to_string());
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!(
                                    "`{symbol}=` cannot change an element: `{place}` is {}, `None` when the {when_none}",
                                    article_and_type(&Ty::Option(Box::new(element)))
                                ),
                                *span,
                            )
                            .with_help(format!(
                                "give the missing element a start value: `{place} = ({place} ?? {start}) {symbol} {operand}`"
                            )),
                        );
                    }
                } else if let Expr::Index { base, index, .. } = target {
                    let base_ty = self.check_place(base);
                    match self.resolve(&base_ty) {
                        Ty::Map(k_ty, v_ty) => {
                            let idx_ty = self.check_expr(index, Some(&k_ty));
                            self.require_comparable(&idx_ty, index.span());
                            let rhs_ty = self.check_expr(value, Some(&v_ty));
                            self.unify(&v_ty, &rhs_ty, *span);
                        }
                        Ty::List(elem_ty) => {
                            let idx_ty = self.check_expr(index, Some(&Ty::Int));
                            self.unify(&Ty::Int, &idx_ty, index.span());
                            let rhs_ty = self.check_expr(value, Some(&elem_ty));
                            self.unify(&elem_ty, &rhs_ty, *span);
                        }
                        other if other != Ty::Error => {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                format!("cannot index-assign into `{}`", other.display()),
                                *span,
                            ));
                        }
                        _ => {}
                    }
                } else {
                    let target_ty = self.check_place(target);
                    let time_operand = match (self.resolve(&target_ty), op) {
                        (
                            Ty::DateTime | Ty::Duration,
                            AssignOp::AddAssign | AssignOp::SubAssign,
                        ) => Some(Ty::Duration),
                        (Ty::Duration, AssignOp::MulAssign | AssignOp::DivAssign) => Some(Ty::Int),
                        _ => None,
                    };
                    if let Some(operand) = time_operand {
                        let rhs_ty = self.check_expr(value, Some(&operand));
                        self.unify_value(&operand, &rhs_ty, value, *span);
                        return Ty::Unit;
                    }
                    let rhs_ty = self.check_expr(value, Some(&target_ty));
                    let bitwise = op.operator().is_some_and(BinOp::is_bitwise);
                    if bitwise {
                        let resolved = self.resolve(&target_ty);
                        if !matches!(resolved, Ty::Int | Ty::Error) {
                            let operator = op.operator().unwrap_or(BinOp::BitAnd);
                            self.report_bitwise_operand(operator, &resolved, *span);
                        } else if matches!(op, AssignOp::ShlAssign | AssignOp::ShrAssign)
                            && let Some(count) = int_literal(value)
                            && count < 0
                        {
                            let symbol = op.operator().unwrap_or(BinOp::Shl).symbol();
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "`{symbol}=` moves the bits by zero places or more, found {count}"
                                    ),
                                    value.span(),
                                )
                                .with_help(format!(
                                    "shift the other way: `{}= {}`",
                                    if *op == AssignOp::ShlAssign { ">>" } else { "<<" },
                                    count.unsigned_abs()
                                )),
                            );
                        }
                    } else if *op != AssignOp::Assign {
                        let resolved = self.resolve(&target_ty);
                        if *op == AssignOp::AddAssign && resolved == Ty::String {
                            self.report_plus_assign_on_text(target, value, *span);
                        } else if !matches!(
                            resolved,
                            Ty::Int | Ty::Float | Ty::Decimal | Ty::BigInt | Ty::Error
                        ) {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                format!(
                                    "compound assignment cannot be applied to `{}`",
                                    resolved.display()
                                ),
                                *span,
                            ));
                        }
                    }
                    self.unify_value(&target_ty, &rhs_ty, value, *span);
                }
                Ty::Unit
            }
            Stmt::Expr(e) => {
                self.mark_statement_ifs(e);
                self.check_expr(e, None)
            }
        }
    }

    /// An `if` without `else` that stands as a statement, with the `if`s that
    /// end its branches, has no value that anything reads.
    fn mark_statement_ifs(&mut self, expr: &Expr) {
        match expr {
            Expr::If {
                then_branch,
                else_branch,
                span,
                ..
            } => {
                if else_branch.is_none() {
                    self.statement_ifs.insert(*span);
                }
                if let Some(tail) = &then_branch.tail {
                    self.mark_statement_ifs(tail);
                }
                if let Some(else_expr) = else_branch {
                    self.mark_statement_ifs(else_expr);
                }
            }
            Expr::Block(block) => {
                if let Some(tail) = &block.tail {
                    self.mark_statement_ifs(tail);
                }
            }
            _ => {}
        }
    }

    /// The type of what an assignment changes: an index on the way to it is
    /// the element itself.
    fn check_place(&mut self, expr: &Expr) -> Ty {
        self.place_chain = true;
        let found = self.check_expr(expr, None);
        self.place_chain = false;
        found
    }

    /// The type of what `receiver` stands for when it is a place with an
    /// index on the way, without reporting anything: the type of the element
    /// that a `mut self` call would change.
    fn place_type_of(&mut self, receiver: &Expr) -> Option<Ty> {
        if !is_element_place(receiver) {
            return None;
        }
        let diagnostics = self.diagnostics.len();
        let warnings = self.warnings.len();
        let found = self.check_place(receiver);
        self.diagnostics.truncate(diagnostics);
        self.warnings.truncate(warnings);
        Some(self.resolve(&found))
    }

    /// Whether `method` changes the element `ty`: a `mut self` method of a
    /// type, an interface or `push`, `pop` and `remove`.
    fn method_changes_receiver(&self, ty: &Ty, method: &str) -> bool {
        match ty {
            Ty::Struct { name, .. } | Ty::Enum { name, .. } => self
                .env
                .methods
                .get(&(name.clone(), method.to_string()))
                .is_some_and(|info| info.receiver == Receiver::MutSelf),
            Ty::Interface { name, .. } => self
                .env
                .interfaces
                .get(name)
                .and_then(|info| info.methods.get(method))
                .is_some_and(|info| info.receiver == Receiver::MutSelf),
            Ty::List(_) => matches!(method, "push" | "pop"),
            Ty::Map(_, _) => method == "remove",
            _ => false,
        }
    }

    /// The receiver of a method that changes it (`mut self`, `push`, `pop`,
    /// `remove`): a place to write back to, never the value an optional
    /// chain read.
    /// `chain_wrapper` is the variant an optional chain unwrapped the
    /// receiver from (`Some`, or `Ok` for a `Result`), if any.
    fn check_changed_receiver(
        &mut self,
        receiver: &Expr,
        method: &str,
        args: &[CallArg],
        chain_wrapper: Option<&str>,
    ) {
        match chain_wrapper {
            Some(wrapper) => self.report_read_only_chain(receiver, wrapper, receiver.span()),
            None if !is_place(receiver) => {
                let what = if matches!(method, "push" | "pop" | "remove") {
                    format!("`{method}` changes the value it is called on")
                } else {
                    format!("`{method}` is a `mut self` method")
                };
                let written: Option<Vec<String>> =
                    args.iter().map(|arg| expr_text(&arg.value)).collect();
                let args = written.map_or_else(|| "...".to_string(), |all| all.join(", "));
                let help = match call_text(receiver) {
                    Some(text) => format!(
                        "keep the value in a `var` first: `var value = {text}`, then `value.{method}({args})`"
                    ),
                    None => format!(
                        "keep the value in a `var` first, then call `{method}` on the `var`"
                    ),
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("{what}, so it needs a `var` or a field or element of one"),
                        receiver.span(),
                    )
                    .with_help(help),
                );
            }
            None => self.check_mutable_lvalue(receiver),
        }
    }

    fn report_read_only_chain(&mut self, base: &Expr, wrapper: &str, span: Span) {
        let text = expr_text(base).unwrap_or_else(|| "place".to_string());
        let write_back = if matches!(base, Expr::Index { .. }) {
            format!("{text} = value")
        } else {
            format!("{text} = {wrapper}(value)")
        };
        self.diagnostics.push(
            Diagnostic::error("typeck", "an optional chain is read only", span).with_help(format!(
                "read the value with `let {wrapper}(value) = {text} else {{ return }}`, change `value`, and write it back with `{write_back}`"
            )),
        );
    }

    fn check_mutable_lvalue(&mut self, expr: &Expr) {
        self.check_mutable_place(expr, false);
    }

    fn check_mutable_place(&mut self, expr: &Expr, through_index: bool) {
        match expr {
            Expr::Ident(name, span) => {
                self.mark_changed(name);
                if self.lookup_local(name).is_none() && self.env.consts.contains_key(name) {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!("`{}` is a `const`", rsc_diagnostics::display_name(name)),
                            *span,
                        )
                        .with_help("copy it into a `var`"),
                    );
                } else if let Some(binding) = self.lookup_local(name) {
                    if self.belongs_outside_current_closure(name) {
                        self.report_closure_mutation(name, *span);
                    } else if !binding.mutable && through_index && !binding.parameter {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!("`{name}` is a `let`, so its elements cannot change"),
                                *span,
                            )
                            .with_help(format!("declare it with `var {name} = …`")),
                        );
                    } else if !binding.mutable {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!("cannot mutate immutable binding `{name}`"),
                                *span,
                            )
                            .with_help(if binding.parameter {
                                format!("a parameter cannot be changed: copy it into a `var` with `var {name}2 = {name}` and change that")
                            } else {
                                format!("declare `{name}` as mutable with `var {name} = ...`")
                            }),
                        );
                    }
                }
            }
            Expr::SelfVal(span) => {
                if let Some(binding) = self.lookup_local("self") {
                    if self.belongs_outside_current_closure("self") {
                        self.report_closure_mutation("self", *span);
                    } else if !binding.mutable {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "cannot mutate `self` in an immutable method",
                                *span,
                            )
                            .with_help("change method receiver from `self` to `mut self`"),
                        );
                    }
                }
            }
            Expr::Field {
                base,
                optional,
                span,
                ..
            } => {
                if *optional {
                    self.report_read_only_chain(base, "Some", *span);
                }
                self.check_mutable_place(base, through_index);
            }
            Expr::Index { base, .. } => self.check_mutable_place(base, true),
            _ => {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    "invalid assignment target",
                    expr.span(),
                ));
            }
        }
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Ty {
        let place = std::mem::replace(&mut self.place_chain, false);
        match expr {
            Expr::Unit(_) => Ty::Unit,
            Expr::Int(_, _) => Ty::Int,
            Expr::Float(_, _) => Ty::Float,
            Expr::Decimal(_, _) => Ty::Decimal,
            Expr::Bool(_, _) => Ty::Bool,
            Expr::String(_, _) => Ty::String,
            Expr::Interpolated(parts, _) => {
                for part in parts {
                    if let InterpPart::Expr(e) = part {
                        self.check_expr(e, None);
                    }
                }
                Ty::String
            }
            Expr::SelfVal(span) => {
                if let Some(b) = self.lookup_local("self") {
                    b.ty
                } else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        "`self` is only available inside `impl` methods",
                        *span,
                    ));
                    Ty::Error
                }
            }
            Expr::Ident(name, _) if name == REPORTED_EXPR => {
                self.skipped_part = true;
                Ty::Error
            }
            Expr::Ident(name, span) => {
                if BUILTIN_VALUES.contains(&name.as_str()) {
                    let inner = if let Some(exp) = expected {
                        if let Ty::Option(t) = self.resolve(exp) {
                            *t
                        } else {
                            self.fresh_var()
                        }
                    } else {
                        self.fresh_var()
                    };
                    return Ty::Option(Box::new(inner));
                }

                if let Some(b) = self.lookup_local(name) {
                    self.mark_read(name);
                    return b.ty;
                }

                if let Some(constant) = self.env.consts.get(name) {
                    return constant.ty.clone();
                }

                if let Some(fn_info) = self.env.functions.get(name).cloned() {
                    let mut mapping = HashMap::new();
                    for tp in &fn_info.type_params {
                        mapping.insert(tp.clone(), self.fresh_var());
                    }
                    self.require_bounds(&fn_info, &mapping, name, BoundSite::Value, *span);
                    return Ty::Fn {
                        params: fn_info
                            .params
                            .iter()
                            .map(|p| self.instantiate(&p.ty, &mapping))
                            .collect(),
                        ret: Box::new(self.instantiate(&fn_info.ret, &mapping)),
                        caps: fn_info.caps,
                    };
                }

                if STD_FUNCTION_MODULES.contains(&name.as_str()) {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!("`{name}` is a module: its functions are called with `::`"),
                            *span,
                        )
                        .with_help(format!(
                            "write `{name}::name(...)` for a function of the standard module `std/{name}`, which a file imports with `use std/{name}`"
                        )),
                    );
                    return Ty::Error;
                }
                let help = rust_type_help(name)
                    .or_else(|| {
                        matches!(name.as_str(), "null" | "undefined" | "nil" | "NULL").then(|| {
                            "RustScript has no null: use `None` with a `T?` type".to_string()
                        })
                    })
                    .unwrap_or_else(|| {
                    "check the spelling; a capability is imported as in `use std/sql::{Sql}`, a function of another module is called as `module::name(...)` after `use module`, built-in types and functions need no import".to_string()
                });
                self.diagnostics.push(
                    Diagnostic::error("typeck", format!("unknown identifier `{name}`"), *span)
                        .with_help(help),
                );
                Ty::Error
            }
            Expr::Path(segs, span) => {
                if segs.len() == 2 {
                    let enum_name = &segs[0];
                    let var_name = &segs[1];
                    if let Some(e_info) = self.env.enums.get(enum_name).cloned()
                        && let Some(v_info) = e_info.variants.get(var_name)
                    {
                        let mut mapping = HashMap::new();
                        let mut args = Vec::new();
                        for tp in &e_info.type_params {
                            let v = self.fresh_var();
                            mapping.insert(tp.clone(), v.clone());
                            args.push(v);
                        }
                        if matches!(v_info, VariantInfo::Unit) {
                            return Ty::Enum {
                                name: enum_name.clone(),
                                args,
                            };
                        }
                    }
                }
                let mut diag = Diagnostic::error(
                    "typeck",
                    format!("unknown path `{}`", segs.join("::")),
                    *span,
                );
                if segs.len() == 2 {
                    let hint = match (segs[0].as_str(), segs[1].as_str()) {
                        ("List", "new") => "write `[]` instead of `List::new()`".to_string(),
                        ("Map", "new") => "write `{}` instead of `Map::new()`".to_string(),
                        (t, m) => format!(
                            "use `.` for static methods (`{t}.{m}(...)` instead of `{t}::{m}(...)`)"
                        ),
                    };
                    diag = diag.with_help(hint);
                }
                self.diagnostics.push(diag);
                Ty::Error
            }
            Expr::Tuple(elems, _) => {
                let exp_elems = expected.and_then(|e| match self.resolve(e) {
                    Ty::Tuple(ts) if ts.len() == elems.len() => Some(ts),
                    _ => None,
                });
                let mut out = Vec::with_capacity(elems.len());
                for (i, el) in elems.iter().enumerate() {
                    let exp_i = exp_elems.as_ref().map(|ts| &ts[i]);
                    out.push(self.check_expr(el, exp_i));
                }
                Ty::Tuple(out)
            }
            Expr::List(elems, span) => {
                let elem_ty = match expected.map(|e| self.resolve(e)) {
                    Some(Ty::List(inner)) => *inner,
                    _ => self.fresh_var(),
                };
                for el in elems {
                    let t = self.check_expr(el, Some(&elem_ty));
                    self.unify(&elem_ty, &t, *span);
                }
                Ty::List(Box::new(self.resolve(&elem_ty)))
            }
            Expr::Map(entries, span) => {
                let (k_ty, v_ty) = match expected.map(|e| self.resolve(e)) {
                    Some(Ty::Map(k, v)) => (*k, *v),
                    _ => (self.fresh_var(), self.fresh_var()),
                };
                for (k, v) in entries {
                    let kt = self.check_expr(k, Some(&k_ty));
                    self.unify(&k_ty, &kt, *span);
                    self.require_comparable(&kt, k.span());
                    let vt = self.check_expr(v, Some(&v_ty));
                    self.unify(&v_ty, &vt, *span);
                }
                Ty::Map(Box::new(self.resolve(&k_ty)), Box::new(self.resolve(&v_ty)))
            }
            Expr::StructLit {
                path,
                type_args,
                spread,
                fields,
                span,
            } => self.check_struct_or_enum_lit(path, type_args, spread.as_deref(), fields, *span),
            Expr::Unary {
                op,
                expr: inner,
                span,
            } => {
                let t = self.check_expr(inner, expected);
                let resolved = self.resolve(&t);
                match op {
                    UnaryOp::Neg => {
                        if !matches!(
                            resolved,
                            Ty::Int
                                | Ty::Float
                                | Ty::Decimal
                                | Ty::BigInt
                                | Ty::Duration
                                | Ty::Error
                        ) {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                format!("unary `-` cannot be applied to `{}`", resolved.display()),
                                *span,
                            ));
                            return Ty::Error;
                        }
                        resolved
                    }
                    UnaryOp::Not if resolved == Ty::Int => Ty::Int,
                    UnaryOp::Not if !matches!(resolved, Ty::Bool | Ty::Var(_) | Ty::Error) => {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!(
                                    "`!` negates a `Bool` or flips the bits of an `Int`, found `{}`",
                                    resolved.display()
                                ),
                                *span,
                            )
                            .with_help("a condition is a `Bool`: compare the value, as in `!(count == 0)` or `text.len() == 0`"),
                        );
                        Ty::Bool
                    }
                    UnaryOp::Not => {
                        self.unify(&Ty::Bool, &resolved, *span);
                        Ty::Bool
                    }
                }
            }
            Expr::Binary { op, lhs, rhs, span } => self.check_binary(*op, lhs, rhs, *span),
            Expr::Range { start, end, .. } => {
                for bound in [start, end] {
                    let bound_ty = self.check_expr(bound, Some(&Ty::Int));
                    self.unify(&Ty::Int, &bound_ty, bound.span());
                }
                Ty::List(Box::new(Ty::Int))
            }
            Expr::Field {
                base,
                field,
                optional,
                span,
            } => {
                self.place_chain = place;
                self.check_field_access(base, field, *optional, *span)
            }
            Expr::Index { base, index, span } => {
                self.place_chain = place;
                let base_ty = self.check_expr(base, None);
                if place {
                    self.env.place_index_spans.insert(*span);
                }
                match self.resolve(&base_ty) {
                    Ty::List(elem) => {
                        let idx_ty = self.check_expr(index, Some(&Ty::Int));
                        self.unify(&Ty::Int, &idx_ty, index.span());
                        if place {
                            *elem
                        } else {
                            // Safe indexing: `items[i]` ALWAYS returns `T?`!
                            Ty::Option(elem)
                        }
                    }
                    Ty::Map(k, v) => {
                        let idx_ty = self.check_expr(index, Some(&k));
                        self.unify(&k, &idx_ty, index.span());
                        self.require_comparable(&idx_ty, index.span());
                        if place {
                            *v
                        } else {
                            // Safe lookup: `map[k]` ALWAYS returns `V?`!
                            Ty::Option(v)
                        }
                    }
                    Ty::Error => Ty::Error,
                    other => {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!("cannot index into value of type `{}`", other.display()),
                            *span,
                        ));
                        Ty::Error
                    }
                }
            }
            Expr::Call {
                callee,
                type_args,
                args,
                span,
            } => {
                let found = self.check_call(callee, type_args, args, expected, *span);
                self.report_named_arguments_left(&callee_text(callee), args, *span);
                found
            }
            Expr::MethodCall {
                receiver,
                method,
                optional,
                type_args,
                args,
                span,
            } => {
                let found = self.check_method_call(
                    receiver, method, *optional, type_args, args, expected, *span,
                );
                let callee = self.method_callee_text(receiver, method);
                self.report_named_arguments_left(&callee, args, *span);
                found
            }
            Expr::Try(inner, span) => {
                self.report_leaving_mock_arm("?", *span);
                let inner_ty = self.check_expr(inner, None);
                match self.resolve(&inner_ty) {
                    Ty::Result(ok_ty, err_ty) => {
                        if !self.in_test {
                            let ret = self.resolve(&self.current_ret);
                            match ret {
                                Ty::Result(_, fn_err) => {
                                    self.unify(&fn_err, &err_ty, *span);
                                }
                                _ => {
                                    self.diagnostics.push(
                                        Diagnostic::error(
                                            "typeck",
                                            format!(
                                                "cannot use `?` on `Result` in function `{}` returning `{}`",
                                                self.current_fn_name,
                                                ret.display()
                                            ),
                                            *span,
                                        )
                                        .with_help(format!(
                                            "change return type of `{}` to `Result<..., {}>`",
                                            self.current_fn_name,
                                            err_ty.display()
                                        )),
                                    );
                                }
                            }
                        }
                        *ok_ty
                    }
                    Ty::Option(some_ty) => {
                        let ret = self.resolve(&self.current_ret);
                        if !self.in_test && !matches!(ret, Ty::Option(_)) {
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "cannot use `?` on `{}` in function `{}` returning `{}`",
                                        Ty::Option(some_ty.clone()).display(),
                                        self.current_fn_name,
                                        ret.display()
                                    ),
                                    *span,
                                )
                                .with_help(
                                    "use `let Some(x) = ... else { return ... }` or `?? default`",
                                ),
                            );
                        }
                        *some_ty
                    }
                    Ty::Error => Ty::Error,
                    other => {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!("`?` can only be applied to `Result` or `Option` (`T?`), found `{}`", other.display()),
                                *span,
                            ),
                        );
                        Ty::Error
                    }
                }
            }
            Expr::Block(b) => self.check_block(b, expected),
            Expr::If {
                cond,
                then_branch,
                else_branch,
                span,
            } => {
                let c_ty = self.check_expr(cond, Some(&Ty::Bool));
                match self.resolve(&c_ty) {
                    found @ (Ty::Int | Ty::Float | Ty::Decimal | Ty::String | Ty::Option(_)) => {
                        let text = condition_text(cond);
                        let help = match (&found, text) {
                            (Ty::Int, Some(text)) => format!("write `if {text} != 0`"),
                            (Ty::Float, Some(text)) => format!("write `if {text} != 0.0`"),
                            (Ty::Decimal, Some(text)) => format!("write `if {text} != 0d`"),
                            (Ty::String, Some(text)) => format!("write `if {text} != \"\"`"),
                            (Ty::Option(_), Some(text)) => format!("write `if {text} != None`"),
                            _ => "write a comparison that gives a `Bool`".to_string(),
                        };
                        self.diagnostics.push(
                            Diagnostic::error("typeck", "an `if` needs a `Bool`", cond.span())
                                .with_help(help),
                        );
                    }
                    _ => {
                        self.unify(&Ty::Bool, &c_ty, cond.span());
                    }
                }
                let then_ty = self.check_block(then_branch, expected);
                if let Some(else_e) = else_branch {
                    if let Expr::Block(block) = else_e.as_ref()
                        && block.stmts.is_empty()
                        && block.tail.is_none()
                        && matches!(self.resolve(&then_ty), Ty::Unit)
                    {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "an empty `else` does nothing",
                                else_e.span(),
                            )
                            .with_help("remove the `else {}`"),
                        );
                    }
                    let branch_expected = expected.unwrap_or(&then_ty);
                    let else_ty = self.check_expr(else_e, Some(branch_expected));
                    if let Some(exp) = expected {
                        self.unify(exp, &then_ty, then_branch.span);
                        self.unify(exp, &else_ty, else_e.span());
                        exp.clone()
                    } else {
                        self.unify(&then_ty, &else_ty, *span);
                        if self.resolve(&then_ty) == Ty::Never {
                            else_ty
                        } else {
                            then_ty
                        }
                    }
                } else {
                    let yielded = self.resolve(&then_ty);
                    let expects_unit =
                        expected.is_some_and(|expected| self.resolve(expected) == Ty::Unit);
                    if !matches!(yielded, Ty::Unit | Ty::Never | Ty::Error | Ty::Var(_))
                        && !expects_unit
                        && !self.statement_ifs.contains(span)
                    {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "an `if` without `else` has no value",
                                *span,
                            )
                            .with_help("add `else { ... }`"),
                        );
                        return Ty::Error;
                    }
                    Ty::Unit
                }
            }
            Expr::For {
                binding,
                iter,
                body,
                span,
            } => {
                let iter_ty = self.check_expr(iter, None);
                let elem_ty = match self.resolve(&iter_ty) {
                    Ty::List(t) => *t,
                    Ty::Map(k, v) => Ty::Tuple(vec![*k, *v]),
                    Ty::Error => Ty::Error,
                    other => {
                        let mut diagnostic = Diagnostic::error(
                            "typeck",
                            format!("cannot iterate over `{}` in `for` loop", other.display()),
                            iter.span(),
                        );
                        if other == Ty::String {
                            let text = expr_text(iter).unwrap_or_else(|| "text".to_string());
                            diagnostic = diagnostic.with_help(format!(
                                "a `String` is not a list: go through its characters with `for c in {text}.chars() {{ ... }}`"
                            ));
                        }
                        self.diagnostics.push(diagnostic);
                        Ty::Error
                    }
                };

                let exp_elem = expected.and_then(|e| match self.resolve(e) {
                    Ty::List(inner) => Some(*inner),
                    _ => None,
                });

                self.push_scope();
                self.report_struct_pattern(binding, None);
                self.bind_pattern(binding, &elem_ty, false);
                if let Some(tail) = &body.tail {
                    self.mark_statement_ifs(tail);
                }
                self.loop_depth += 1;
                let body_ty = self.check_block(body, exp_elem.as_ref());
                self.loop_depth -= 1;
                self.pop_scope();

                let resolved_body = self.resolve(&body_ty);
                if body.tail.is_some() && !matches!(resolved_body, Ty::Unit | Ty::Never) {
                    self.env.list_for_spans.insert(*span);
                    Ty::List(Box::new(resolved_body))
                } else {
                    if let Some(Expr::If {
                        else_branch: None,
                        span: if_span,
                        ..
                    }) = body.tail.as_deref()
                        && matches!(expected.map(|e| self.resolve(e)), Some(Ty::List(_)))
                    {
                        self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    "`if` without `else` at the end of a `for` loop evaluates to `()`, not a list element",
                                    *if_span,
                                )
                                .with_help(
                                    "filter in `for` expressions with `if !cond { continue }` followed by the yielded value",
                                ),
                            );
                    }
                    Ty::Unit
                }
            }
            Expr::Match {
                scrutinee,
                arms,
                span,
            } => {
                let scrut_ty = self.check_expr(scrutinee, None);
                if self.resolve(&scrut_ty) == Ty::Bool {
                    self.report_match_on_a_bool(scrutinee, arms, *span);
                }
                if let Ty::Interface { name, .. } = self.resolve(&scrut_ty)
                    && let Some(arm) = arms
                        .iter()
                        .find(|arm| matches!(arm.pattern, Pattern::Variant { .. }))
                {
                    let value = expr_text(scrutinee).unwrap_or_else(|| "value".to_string());
                    let method = self
                        .env
                        .interfaces
                        .get(&name)
                        .and_then(|info| info.methods.values().next())
                        .map(|method| {
                            let blanks: Vec<&str> = method.params.iter().map(|_| "...").collect();
                            format!("`{value}.{}({})`", method.name, blanks.join(", "))
                        });
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            "an interface value is matched by calling its methods",
                            arm.pattern.span(),
                        )
                        .with_help(match method {
                            Some(call) => format!("ask `{name}` through its methods, as in {call}"),
                            None => format!("ask `{name}` through its methods"),
                        }),
                    );
                    self.skipped_part = true;
                    return Ty::Error;
                }
                let result_ty = expected.cloned().unwrap_or_else(|| self.fresh_var());

                for arm in arms {
                    self.push_scope();
                    self.report_struct_pattern(&arm.pattern, expr_text(scrutinee));
                    self.bind_pattern(&arm.pattern, &scrut_ty, false);
                    if let Some(guard) = &arm.guard {
                        let g_ty = self.check_expr(guard, Some(&Ty::Bool));
                        self.unify(&Ty::Bool, &g_ty, guard.span());
                        self.report_guard_on_a_pattern_that_matches_everything(
                            arm, guard, scrutinee,
                        );
                    }
                    let b_ty = self.check_expr(&arm.body, Some(&result_ty));
                    self.unify(&result_ty, &b_ty, arm.span);
                    self.pop_scope();
                }

                self.report_unreachable_arms(arms);
                self.check_exhaustiveness(&scrut_ty, arms, *span);
                self.resolve(&result_ty)
            }
            Expr::Closure {
                params,
                return_type,
                capabilities,
                body,
                span,
            } => {
                self.report_closure_that_only_calls_a_function(params, capabilities, body, *span);
                let exp_fn = expected.map(|e| self.resolve(e));
                let (exp_params, exp_ret) = match exp_fn {
                    Some(Ty::Fn {
                        params: ps, ret, ..
                    }) => (Some(ps), Some(*ret)),
                    _ => (None, None),
                };

                self.push_scope();
                self.closure_scope_floors.push(self.scopes.len() - 1);
                let mut param_tys = Vec::with_capacity(params.len());
                for (i, p) in params.iter().enumerate() {
                    let p_ty = if let Some(ann) = &p.ty {
                        self.lower_type_expr(ann, &[])
                    } else if let Some(eps) = &exp_params {
                        eps.get(i).cloned().unwrap_or_else(|| self.fresh_var())
                    } else {
                        self.fresh_var()
                    };
                    let written = p.ty.is_some().then_some(&p_ty);
                    self.report_parameter_named_like_a_const(&p.name, written, p.span);
                    self.define_parameter(p.name.clone(), p_ty.clone());
                    param_tys.push(p_ty);
                }

                let ret_ann = return_type
                    .as_ref()
                    .map(|r| self.lower_type_expr(r, &[]))
                    .or(exp_ret);

                let explicit_opt = (!capabilities.is_empty())
                    .then(|| capabilities.iter().cloned().collect::<BTreeSet<String>>());
                let prev_collector = self
                    .closure_cap_collector
                    .replace((explicit_opt, BTreeSet::new()));
                let prev_ret = self.current_ret.clone();
                if let Some(r) = &ret_ann {
                    self.current_ret = r.clone();
                }
                let prev_in_mock_arm = std::mem::replace(&mut self.in_mock_arm, false);

                let outer_loops = std::mem::replace(&mut self.loop_depth, 0);
                self.closure_depth += 1;
                let body_ty = self.check_block(body, ret_ann.as_ref());
                self.closure_depth -= 1;
                self.loop_depth = outer_loops;
                self.in_mock_arm = prev_in_mock_arm;
                if let Some(r) = &ret_ann {
                    self.unify(r, &body_ty, body.span);
                }

                self.current_ret = prev_ret;
                let (explicit_back, used_caps) = self
                    .closure_cap_collector
                    .take()
                    .unwrap_or((None, BTreeSet::new()));
                self.closure_cap_collector = prev_collector;
                self.closure_scope_floors.pop();
                self.pop_scope();

                if self.closure_cap_collector.is_none() {
                    self.used_fn_caps.extend(used_caps.iter().cloned());
                }
                let caps = explicit_back.unwrap_or(used_caps);

                Ty::Fn {
                    params: param_tys,
                    ret: Box::new(ret_ann.unwrap_or(body_ty)),
                    caps,
                }
            }
            Expr::Mock {
                capability,
                arms,
                body,
                span,
            } => {
                if !self.in_test {
                    self.diagnostics.push(
                        Diagnostic::error("typeck", "`mock` is only for tests", *span)
                            .with_help("move this into `test \"…\" { … }`"),
                    );
                }
                let Some(cap_methods) = self.env.capabilities.get(capability).cloned() else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!("unknown capability `{capability}` in `mock`"),
                        *span,
                    ));
                    return self.check_block(body, expected);
                };

                let mut mocked: HashSet<&str> = HashSet::new();
                for arm in arms {
                    if !mocked.insert(arm.method.as_str()) {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!("`{}` is mocked twice in this `mock`", arm.method),
                                arm.span,
                            )
                            .with_help("remove one arm"),
                        );
                        continue;
                    }
                    if let Some(m_info) = cap_methods.get(&arm.method)
                        && capability == "Sql"
                        && arm.method == "transaction"
                        && matches!(m_info.params.as_slice(), [body] if matches!(body.ty, Ty::Fn { .. }))
                    {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!(
                                    "`transaction` is not an arm of `mock {capability}`: the body runs against the arms of the methods it calls"
                                ),
                                arm.span,
                            )
                            .with_help("remove the `transaction` arm"),
                        );
                    } else if let Some(m_info) = cap_methods.get(&arm.method) {
                        self.push_scope();
                        let mut mapping = HashMap::new();
                        for tp in &m_info.type_params {
                            mapping.insert(tp.clone(), Ty::Dynamic);
                        }
                        if arm.params.len() != m_info.params.len() {
                            let wanted = m_info.params.len();
                            let mut written: Vec<String> =
                                arm.params.iter().take(wanted).cloned().collect();
                            written.resize(wanted, "_".to_string());
                            let has = match m_info.params.as_slice() {
                                [] => "the method has no parameters".to_string(),
                                [one] => format!("the method has `{}`", one.name),
                                [first @ .., last] => format!(
                                    "the method has {} and `{}`",
                                    first
                                        .iter()
                                        .map(|p| format!("`{}`", p.name))
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                    last.name
                                ),
                            };
                            let fix = if wanted == 0 {
                                format!("write `{}() => ...`", arm.method)
                            } else {
                                format!(
                                    "name every parameter, with `_` for one that is not used: `{}({}) => ...`",
                                    arm.method,
                                    written.join(", ")
                                )
                            };
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "`{capability}.{}` has {}, the arm names {}",
                                        arm.method,
                                        match wanted {
                                            0 => "no parameters".to_string(),
                                            1 => "1 parameter".to_string(),
                                            n => format!("{n} parameters"),
                                        },
                                        arm.params.len()
                                    ),
                                    arm.span,
                                )
                                .with_help(format!("{fix} ({has})")),
                            );
                        }
                        for (i, p_name) in arm.params.iter().enumerate() {
                            let p_ty = m_info
                                .params
                                .get(i)
                                .map(|p| self.instantiate(&p.ty, &mapping))
                                .unwrap_or_else(|| self.fresh_var());
                            self.define_local(p_name.clone(), p_ty, false);
                        }
                        let exp_ret = self.instantiate(&m_info.ret, &mapping);
                        let prev_in_mock_arm = std::mem::replace(&mut self.in_mock_arm, true);
                        let arm_ty = self.check_expr(&arm.body, Some(&exp_ret));
                        self.in_mock_arm = prev_in_mock_arm;
                        self.unify(&exp_ret, &arm_ty, arm.span);
                        self.pop_scope();
                    } else {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!("capability `{capability}` has no method `{}`", arm.method),
                            arm.span,
                        ));
                    }
                }

                self.mocked_caps.push(capability.clone());
                let out = self.check_block(body, expected);
                self.mocked_caps.pop();
                out
            }
            Expr::Html(el) => {
                self.check_html_element(el);
                Ty::Html
            }
            Expr::Return(val, span) => {
                self.report_leaving_mock_arm("return", *span);
                let ret_expected = self.current_ret.clone();
                let actual = if let Some(v) = val {
                    self.check_expr(v, Some(&ret_expected))
                } else {
                    Ty::Unit
                };
                self.unify(&ret_expected, &actual, *span);
                Ty::Never
            }
            Expr::Break(span) => {
                if self.loop_depth == 0 {
                    let diagnostic = if self.closure_depth > 0 {
                        Diagnostic::error("typeck", "`break` cannot leave a closure", *span)
                            .with_help(
                                "return a value from the closure and write `break` in the loop",
                            )
                    } else {
                        Diagnostic::error(
                            "typeck",
                            "`break` can only be used inside a `for` loop",
                            *span,
                        )
                    };
                    self.diagnostics.push(diagnostic);
                }
                Ty::Never
            }
            Expr::Continue(span) => {
                if self.loop_depth == 0 {
                    let diagnostic = if self.closure_depth > 0 {
                        Diagnostic::error("typeck", "`continue` cannot leave a closure", *span)
                            .with_help(
                                "return a value from the closure and write `continue` in the loop",
                            )
                    } else {
                        Diagnostic::error(
                            "typeck",
                            "`continue` can only be used inside a `for` loop",
                            *span,
                        )
                    };
                    self.diagnostics.push(diagnostic);
                }
                Ty::Never
            }
        }
    }

    fn check_html_element(&mut self, el: &HtmlElement) {
        for attr in &el.attrs {
            if attr.name.to_ascii_lowercase().starts_with("on")
                && !matches!(attr.value, Expr::String(..) | Expr::Bool(..))
            {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        "an event handler attribute takes no interpolated value",
                        attr.span,
                    )
                    .with_help(
                        "set the handler in a script file and pass data through a `data-` attribute",
                    ),
                );
            }
            let t = self.check_expr(&attr.value, None);
            let resolved = self.resolve(&t);
            if !matches!(
                resolved,
                Ty::String | Ty::Bool | Ty::Int | Ty::Option(_) | Ty::Error
            ) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "HTML attribute `{}` expects `String`, `Int`, or `Bool`, found `{}`",
                            attr.name,
                            resolved.display()
                        ),
                        attr.span,
                    )
                    .with_help("convert value to string with `\"${...}\"`"),
                );
            }
        }
        for child in &el.children {
            match child {
                HtmlChild::Text(_, _) => {}
                HtmlChild::Element(sub) => self.check_html_element(sub),
                HtmlChild::Expr(e) => {
                    self.mark_statement_ifs(e);
                    let t = self.check_expr(e, None);
                    let resolved = self.resolve(&t);
                    match resolved {
                        Ty::Html
                        | Ty::String
                        | Ty::Int
                        | Ty::Decimal
                        | Ty::BigInt
                        | Ty::Unit
                        | Ty::Error => {}
                        Ty::List(inner)
                            if matches!(self.resolve(&inner), Ty::Html | Ty::String) => {}
                        Ty::Option(inner)
                            if matches!(self.resolve(&inner), Ty::Html | Ty::String) => {}
                        other => {
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "HTML child interpolation expects `Html`, `List<Html>`, or `String`, found `{}`",
                                        other.display()
                                    ),
                                    e.span(),
                                )
                                .with_help("format non-string values with `\"${...}\"`"),
                            );
                        }
                    }
                }
            }
        }
    }

    fn check_struct_or_enum_lit(
        &mut self,
        path: &[String],
        type_args: &[TypeExpr],
        spread: Option<&Expr>,
        fields: &[StructInitField],
        span: Span,
    ) -> Ty {
        if path.len() == 1 {
            let s_name = &path[0];
            let Some(s_info) = self.env.structs.get(s_name).cloned() else {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!("unknown struct `{s_name}`"),
                    span,
                ));
                return Ty::Error;
            };

            let mut mapping = HashMap::new();
            let mut resolved_args = Vec::new();
            for (i, tp) in s_info.type_params.iter().enumerate() {
                let arg_ty = type_args
                    .get(i)
                    .map(|te| self.lower_type_expr(te, &[]))
                    .unwrap_or_else(|| self.fresh_var());
                mapping.insert(tp.clone(), arg_ty.clone());
                resolved_args.push(arg_ty);
            }

            let struct_ty = Ty::Struct {
                name: s_name.clone(),
                args: resolved_args,
            };

            if let Some(sp_expr) = spread {
                let sp_ty = self.check_expr(sp_expr, Some(&struct_ty));
                self.unify(&struct_ty, &sp_ty, sp_expr.span());
            }

            let mut provided = BTreeSet::new();
            for f in fields {
                provided.insert(f.name.clone());
                if let Some(decl_f) = s_info.fields.iter().find(|df| df.name == f.name) {
                    self.report_private_field(s_name, decl_f, f.span);
                    let expected_f = self.instantiate(&decl_f.ty, &mapping);
                    let actual_f = self.check_expr(&f.value, Some(&expected_f));
                    self.unify_value(&expected_f, &actual_f, &f.value, f.span);
                } else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!("struct `{s_name}` has no field `{}`", f.name),
                        f.span,
                    ));
                }
            }

            if spread.is_none() {
                let missing: Vec<String> = s_info
                    .fields
                    .iter()
                    .filter(|df| !df.has_default && !provided.contains(&df.name))
                    .map(|df| df.name.clone())
                    .collect();
                let hides_a_field = s_info
                    .fields
                    .iter()
                    .any(|df| !df.is_pub && missing.contains(&df.name))
                    && self.is_outside(self.struct_modules.get(s_name), span);
                if hides_a_field {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!(
                                "`{s_name}` has private fields, so it is built inside its module"
                            ),
                            span,
                        )
                        .with_help(format!(
                            "call a `pub fn` of that module that returns a `{s_name}`"
                        )),
                    );
                } else if !missing.is_empty() {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!(
                                "missing required field(s) in `{s_name}`: {}",
                                missing
                                    .iter()
                                    .map(|m| format!("`{m}`"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                            span,
                        )
                        .with_help(format!(
                            "initialize `{}: ...` inside `{s_name} {{ ... }}`",
                            missing[0]
                        )),
                    );
                }
            }

            self.resolve(&struct_ty)
        } else if path.len() == 2 {
            let e_name = &path[0];
            let v_name = &path[1];
            let Some(e_info) = self.env.enums.get(e_name).cloned() else {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!("unknown enum `{e_name}`"),
                    span,
                ));
                return Ty::Error;
            };
            let Some(VariantInfo::Struct(v_fields)) = e_info.variants.get(v_name).cloned() else {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!("`{e_name}::{v_name}` is not a struct variant"),
                    span,
                ));
                return Ty::Error;
            };

            let mut mapping = HashMap::new();
            let mut resolved_args = Vec::new();
            for (i, tp) in e_info.type_params.iter().enumerate() {
                let arg_ty = type_args
                    .get(i)
                    .map(|te| self.lower_type_expr(te, &[]))
                    .unwrap_or_else(|| self.fresh_var());
                mapping.insert(tp.clone(), arg_ty.clone());
                resolved_args.push(arg_ty);
            }

            let mut provided = BTreeSet::new();
            for f in fields {
                provided.insert(f.name.clone());
                if let Some(decl_f) = v_fields.iter().find(|df| df.name == f.name) {
                    let expected_f = self.instantiate(&decl_f.ty, &mapping);
                    let actual_f = self.check_expr(&f.value, Some(&expected_f));
                    self.unify_value(&expected_f, &actual_f, &f.value, f.span);
                } else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!("variant `{e_name}::{v_name}` has no field `{}`", f.name),
                        f.span,
                    ));
                }
            }

            let missing: Vec<String> = v_fields
                .iter()
                .filter(|df| !df.has_default && !provided.contains(&df.name))
                .map(|df| df.name.clone())
                .collect();
            if !missing.is_empty() {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!(
                        "missing field(s) in `{e_name}::{v_name}`: {}",
                        missing.join(", ")
                    ),
                    span,
                ));
            }

            Ty::Enum {
                name: e_name.clone(),
                args: resolved_args,
            }
        } else {
            Ty::Error
        }
    }

    fn check_binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, span: Span) -> Ty {
        match op {
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                self.check_bitwise(op, lhs, rhs)
            }
            BinOp::NullCoalesce => {
                let l_ty = self.check_expr(lhs, None);
                match self.resolve(&l_ty) {
                    Ty::Option(inner) => {
                        // Support chained `a ?? b ?? default` where `b` is ALSO `T?`!
                        let r_ty = self.check_expr(rhs, Some(&inner));
                        let r_resolved = self.resolve(&r_ty);
                        if let Ty::Option(r_inner) = r_resolved {
                            self.unify(&inner, &r_inner, span);
                            Ty::Option(inner)
                        } else {
                            self.unify(&inner, &r_resolved, span);
                            *inner
                        }
                    }
                    Ty::Error => Ty::Error,
                    other => {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!(
                                "`??` requires an optional type `T?` on the left, found `{}`",
                                other.display()
                            ),
                            lhs.span(),
                        ));
                        self.check_expr(rhs, None)
                    }
                }
            }
            BinOp::And | BinOp::Or => {
                let l = self.check_expr(lhs, Some(&Ty::Bool));
                let r = self.check_expr(rhs, Some(&Ty::Bool));
                self.unify(&Ty::Bool, &l, lhs.span());
                self.unify(&Ty::Bool, &r, rhs.span());
                Ty::Bool
            }
            BinOp::Eq | BinOp::NotEq => {
                let l = self.check_expr(lhs, None);
                if matches!(rhs, Expr::Ident(none, _) if none == "None")
                    && let found @ (Ty::Int
                    | Ty::Float
                    | Ty::Decimal
                    | Ty::Bool
                    | Ty::String
                    | Ty::List(_)
                    | Ty::Map(_, _)
                    | Ty::Struct { .. }
                    | Ty::Enum { .. }) = self.resolve(&l)
                {
                    let subject = expr_text(lhs).unwrap_or_else(|| "this value".to_string());
                    let kind = found.display();
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!(
                                "`{subject}` is {} `{kind}`, not an optional",
                                if kind.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" }
                            ),
                            span,
                        )
                        .with_help(format!(
                            "only a `T?` is compared with `None`: compare `{subject}` with a `{kind}`, or declare it as `{kind}?`"
                        )),
                    );
                    return Ty::Bool;
                }
                let r = self.check_expr(rhs, Some(&l));
                if !self.report_int_mixed_with_decimal(lhs, &l, rhs, &r) {
                    self.unify(&l, &r, span);
                }
                self.report_comparison_with_a_truth_value(op, lhs, &l, rhs, &r, span);
                self.require_comparable(&l, span);
                Ty::Bool
            }
            BinOp::Lt | BinOp::LtEq | BinOp::Gt | BinOp::GtEq => {
                let l = self.check_expr(lhs, None);
                let r = self.check_expr(rhs, Some(&l));
                if self.report_int_mixed_with_decimal(lhs, &l, rhs, &r) {
                    return Ty::Bool;
                }
                self.unify(&l, &r, span);
                let resolved = self.resolve(&l);
                if let Ty::Param(param) = &resolved
                    && self.current_bounds.is_some()
                {
                    if !self.is_ordered(&resolved) {
                        let param = param.clone();
                        self.report_unbounded_param(&param, Bound::Ordered, span);
                    }
                } else if !matches!(
                    resolved,
                    Ty::Int
                        | Ty::Float
                        | Ty::Decimal
                        | Ty::BigInt
                        | Ty::String
                        | Ty::DateTime
                        | Ty::Date
                        | Ty::Duration
                        | Ty::Error
                ) {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!("cannot compare values of type `{}`", resolved.display()),
                        span,
                    ));
                }
                Ty::Bool
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let l = self.check_expr(lhs, None);
                if let Some(ty) = self.check_time_arithmetic(op, &l, lhs, rhs, span) {
                    return ty;
                }
                let r = self.check_expr(rhs, Some(&l));
                if self.report_int_mixed_with_decimal(lhs, &l, rhs, &r) {
                    return if self.resolve(&l) == Ty::BigInt || self.resolve(&r) == Ty::BigInt {
                        Ty::BigInt
                    } else {
                        Ty::Decimal
                    };
                }
                if !self.unify(&l, &r, span) {
                    return Ty::Error;
                }
                let resolved = self.resolve(&l);
                if op == BinOp::Add && resolved == Ty::String {
                    self.report_plus_on_texts(lhs, rhs, span);
                    return resolved;
                }
                if op == BinOp::Add && matches!(resolved, Ty::List(_) | Ty::Bytes) {
                    return resolved;
                }
                if !matches!(
                    resolved,
                    Ty::Int | Ty::Float | Ty::Decimal | Ty::BigInt | Ty::Error
                ) {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "arithmetic operator cannot be applied to `{}`",
                            resolved.display()
                        ),
                        span,
                    ));
                    return Ty::Error;
                }
                resolved
            }
        }
    }

    /// `a & b`, `a | b`, `a ^ b`, `a << n`, `a >> n`: both operands are
    /// `Int`, and a shift count written as a literal is zero or more.
    fn check_bitwise(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Ty {
        let mut fits = true;
        for side in [lhs, rhs] {
            let found = self.check_expr(side, Some(&Ty::Int));
            let resolved = self.resolve(&found);
            match resolved {
                Ty::Int | Ty::Error => {}
                Ty::Var(_) => {
                    self.unify(&Ty::Int, &resolved, side.span());
                }
                other => {
                    if fits {
                        self.report_bitwise_operand(op, &other, side.span());
                    }
                    fits = false;
                }
            }
        }
        if !fits {
            return Ty::Error;
        }
        if matches!(op, BinOp::Shl | BinOp::Shr)
            && let Some(count) = int_literal(rhs)
            && count < 0
        {
            let symbol = op.symbol();
            let other = if op == BinOp::Shl { ">>" } else { "<<" };
            let value = expr_text(lhs).unwrap_or_else(|| "x".to_string());
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{symbol}` moves the bits by zero places or more, found {count}"),
                    rhs.span(),
                )
                .with_help(format!(
                    "shift the other way: `{value} {other} {}`",
                    count.unsigned_abs()
                )),
            );
        }
        Ty::Int
    }

    fn report_bitwise_operand(&mut self, op: BinOp, found: &Ty, span: Span) {
        let symbol = op.symbol();
        let help = match (op, found) {
            (BinOp::BitAnd, Ty::Bool) => "both of two truth values is `a && b`".to_string(),
            (BinOp::BitOr, Ty::Bool) => "at least one of two truth values is `a || b`".to_string(),
            (BinOp::BitXor, Ty::Bool) => "exactly one of two truth values is `a != b`".to_string(),
            (BinOp::BitXor, Ty::Float) => {
                "`^` is the exclusive or of bits, not a power: write `x.pow(y)` after `use std/math`"
                    .to_string()
            }
            _ => "the bit operators `&` `|` `^` `<<` `>>` work on `Int` only".to_string(),
        };
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!(
                    "`{symbol}` works on the bits of an `Int`, found `{}`",
                    found.display()
                ),
                span,
            )
            .with_help(help),
        );
    }

    /// `moment + duration`, `later - earlier`, `duration * 3`: what the
    /// operators do with times. `None` when the left side is no time.
    fn check_time_arithmetic(
        &mut self,
        op: BinOp,
        l: &Ty,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
    ) -> Option<Ty> {
        let left = self.resolve(l);
        let symbol = op.symbol();
        match (&left, op) {
            (Ty::DateTime, BinOp::Add) => {
                let r = self.check_expr(rhs, Some(&Ty::Duration));
                self.unify(&Ty::Duration, &r, rhs.span());
                Some(Ty::DateTime)
            }
            (Ty::DateTime, BinOp::Sub) => {
                let r = self.check_expr(rhs, None);
                match self.resolve(&r) {
                    Ty::DateTime => Some(Ty::Duration),
                    Ty::Duration => Some(Ty::DateTime),
                    Ty::Error => Some(Ty::Error),
                    other => {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                format!(
                                    "`-` takes a `DateTime` or a `Duration` from a `DateTime`, not {}",
                                    article_and_type(&other)
                                ),
                                rhs.span(),
                            )
                            .with_help("`later - earlier` is the `Duration` between two times; `moment - Duration.hours(1)` is an hour earlier"),
                        );
                        Some(Ty::Error)
                    }
                }
            }
            (Ty::Duration, BinOp::Mul | BinOp::Div) => {
                let r = self.check_expr(rhs, Some(&Ty::Int));
                self.unify(&Ty::Int, &r, rhs.span());
                Some(Ty::Duration)
            }
            (Ty::Duration, BinOp::Add | BinOp::Sub) => {
                let r = self.check_expr(rhs, Some(&Ty::Duration));
                if self.resolve(&r) == Ty::DateTime && op == BinOp::Add {
                    let moment = expr_text(rhs).unwrap_or_else(|| "moment".to_string());
                    let duration = expr_text(lhs).unwrap_or_else(|| "duration".to_string());
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            "a `Duration` is added to a `DateTime`, not the other way round",
                            span,
                        )
                        .with_help(format!("write `{moment} + {duration}`")),
                    );
                    return Some(Ty::Error);
                }
                self.unify(&Ty::Duration, &r, rhs.span());
                Some(Ty::Duration)
            }
            (Ty::DateTime | Ty::Duration | Ty::Date | Ty::Zone, _) => {
                self.check_expr(rhs, None);
                let help = match (&left, op) {
                    (Ty::Duration, BinOp::Rem) => {
                        "`duration.truncate(unit)` rounds down to a whole number of `unit`".to_string()
                    }
                    (Ty::Date, BinOp::Sub) => {
                        "`earlier.days_until(later)` is the number of days between two dates".to_string()
                    }
                    (Ty::Date, BinOp::Add) => {
                        "`date.add_days(1)`, `date.add_months(1)` and `date.add_years(1)` move a date".to_string()
                    }
                    (Ty::DateTime, _) => "a `DateTime` takes `+` and `-` with a `Duration`".to_string(),
                    _ => "a `Duration` takes `+` and `-` with a `Duration`, `*` and `/` with an `Int`".to_string(),
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "`{symbol}` cannot be applied to {}",
                            article_and_type(&left)
                        ),
                        span,
                    )
                    .with_help(help),
                );
                Some(Ty::Error)
            }
            _ => None,
        }
    }

    /// `fn(x) { double(x) }` is `double`.
    fn report_closure_that_only_calls_a_function(
        &mut self,
        params: &[ClosureParam],
        capabilities: &[String],
        body: &Block,
        span: Span,
    ) {
        let Some(tail) = body.tail.as_deref() else {
            return;
        };
        let Expr::Call {
            callee,
            type_args,
            args,
            ..
        } = tail
        else {
            return;
        };
        let Expr::Ident(name, _) = callee.as_ref() else {
            return;
        };
        let own_parameters = args.iter().zip(params).all(|(arg, param)| {
            arg.label.is_none() && matches!(&arg.value, Expr::Ident(read, _) if *read == param.name)
        });
        if !body.stmts.is_empty()
            || !type_args.is_empty()
            || !capabilities.is_empty()
            || params.is_empty()
            || args.len() != params.len()
            || !own_parameters
            || self.lookup_local(name).is_some()
            || !self
                .env
                .functions
                .get(name)
                .is_some_and(|info| info.params.len() == params.len())
        {
            return;
        }
        self.warnings.push(
            Diagnostic::warning(
                format!(
                    "a closure that only calls `{name}` with its own parameters is written `{name}`"
                ),
                span,
            )
            .with_help(format!("write `{name}`"))
            .with_fix(span, name.clone()),
        );
    }

    /// A guard on a binding or `_` is a condition on the whole value: it is an
    /// `if`. A guard on a pattern that can fail stays, because a failing guard
    /// goes on with the next arm.
    fn report_guard_on_a_pattern_that_matches_everything(
        &mut self,
        arm: &MatchArm,
        guard: &Expr,
        scrutinee: &Expr,
    ) {
        if !matches!(arm.pattern, Pattern::Wildcard(_) | Pattern::Ident(..)) {
            return;
        }
        let value = condition_text(scrutinee).unwrap_or_else(|| "...".to_string());
        let named = |text: Option<String>| {
            let text = text.unwrap_or_else(|| "...".to_string());
            match &arm.pattern {
                Pattern::Ident(binding, _) => replace_name(&text, binding, &value),
                _ => text,
            }
        };
        let condition = named(condition_text(guard));
        let body = named(expr_text(&arm.body));
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                "a guard on a pattern that matches everything is an `if`",
                guard.span(),
            )
            .with_help(format!(
                "write `if {condition} {{ {body} }} else {{ ... }}`"
            )),
        );
    }

    /// `match done { true => a, false => b }` is `if done { a } else { b }`.
    fn report_match_on_a_bool(&mut self, scrutinee: &Expr, arms: &[MatchArm], span: Span) {
        let is_bool = |arm: &&MatchArm, value: bool| {
            arm.guard.is_none()
                && matches!(&arm.pattern, Pattern::Literal(literal) if matches!(literal.as_ref(), Expr::Bool(written, _) if *written == value))
        };
        let true_arm = arms.iter().find(|arm| is_bool(arm, true));
        let false_arm = arms.iter().find(|arm| is_bool(arm, false));
        let rest_arm = arms.iter().find(|arm| {
            arm.guard.is_none() && matches!(arm.pattern, Pattern::Wildcard(_) | Pattern::Ident(..))
        });
        let body_text = |arm: Option<&MatchArm>| {
            arm.and_then(|arm| expr_text(&arm.body))
                .unwrap_or_else(|| "...".to_string())
        };
        let then_arm = true_arm.or(rest_arm.filter(|_| false_arm.is_some()));
        let else_arm = false_arm.or(rest_arm.filter(|_| true_arm.is_some()));
        let condition = condition_text(scrutinee).unwrap_or_else(|| "...".to_string());
        self.warnings.push(
            Diagnostic::warning("a `match` on a `Bool` is written `if`", span).with_help(format!(
                "write `if {condition} {{ {} }} else {{ {} }}`",
                body_text(then_arm),
                body_text(else_arm)
            )),
        );
    }

    /// `first + last` is `"${first}${last}"`.
    fn report_plus_on_texts(&mut self, lhs: &Expr, rhs: &Expr, span: Span) {
        let mut operands = Vec::new();
        operands_of_a_chain_of_additions(lhs, &mut operands);
        operands_of_a_chain_of_additions(rhs, &mut operands);
        let joined: String = operands
            .iter()
            .map(|operand| match operand {
                Expr::String(text, _) if !text.contains(['"', '\\', '\n', '$']) => text.clone(),
                other => format!(
                    "${{{}}}",
                    expr_text(other).unwrap_or_else(|| "...".to_string())
                ),
            })
            .collect();
        const MESSAGE: &str = "`+` does not join texts";
        self.diagnostics.retain(|earlier| {
            earlier.message != MESSAGE
                || earlier.span.start < span.start
                || earlier.span.end > span.end
        });
        self.diagnostics.push(
            Diagnostic::error("typeck", MESSAGE, span).with_help(format!("write `\"{joined}\"`")),
        );
    }

    /// `s += "b"` is `s = "${s}b"`.
    fn report_plus_assign_on_text(&mut self, target: &Expr, value: &Expr, span: Span) {
        let place = expr_text(target).unwrap_or_else(|| "text".to_string());
        let added = match value {
            Expr::String(text, _) if !text.contains(['"', '\\', '\n', '$']) => text.clone(),
            other => format!(
                "${{{}}}",
                expr_text(other).unwrap_or_else(|| "...".to_string())
            ),
        };
        self.diagnostics.push(
            Diagnostic::error("typeck", "`+=` does not join texts", span)
                .with_help(format!("write `{place} = \"${{{place}}}{added}\"`")),
        );
    }

    /// `point = Point { ...point, x: 2 }` is `point.x = 2`.
    fn report_variable_rebuilt_from_itself(&mut self, target: &Expr, value: &Expr, span: Span) {
        let (
            Expr::Ident(variable, _),
            Expr::StructLit {
                spread: Some(spread),
                fields,
                ..
            },
        ) = (target, value)
        else {
            return;
        };
        if !matches!(spread.as_ref(), Expr::Ident(source, _) if source == variable) {
            return;
        }
        if fields.len() > 1
            && fields
                .iter()
                .any(|field| rsc_parser::visit::mentions(&field.value, variable))
        {
            return;
        }
        let assignments: Vec<String> = fields
            .iter()
            .map(|field| {
                format!(
                    "{variable}.{} = {}",
                    field.name,
                    expr_text(&field.value).unwrap_or_else(|| "...".to_string())
                )
            })
            .collect();
        let help = match assignments.as_slice() {
            [] => "remove the line: it changes nothing".to_string(),
            [one] => format!("write `{one}`"),
            several => format!(
                "write one assignment per field: {}",
                several
                    .iter()
                    .map(|one| format!("`{one}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        self.warnings.push(
            Diagnostic::warning(
                format!(
                    "a field of `{variable}` is changed by assigning it, not by building `{variable}` again"
                ),
                span,
            )
            .with_help(help),
        );
    }

    /// `done == false` and `done == true` are `!done` and `done`.
    fn report_comparison_with_a_truth_value(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        lhs_ty: &Ty,
        rhs: &Expr,
        rhs_ty: &Ty,
        span: Span,
    ) {
        let (value, other, other_ty) = match (lhs, rhs) {
            (_, Expr::Bool(value, _)) => (*value, lhs, lhs_ty),
            (Expr::Bool(value, _), _) => (*value, rhs, rhs_ty),
            _ => return,
        };
        if self.resolve(other_ty) != Ty::Bool {
            return;
        }
        let positive = (op == BinOp::Eq) == value;
        let help = match condition_text(other) {
            Some(text) if positive => format!("write `{text}`"),
            Some(text) => match other {
                Expr::Unary {
                    op: UnaryOp::Not,
                    expr: inner,
                    ..
                } => match condition_text(inner) {
                    Some(inner_text) => format!("write `{inner_text}`"),
                    None => format!("write `!({text})`"),
                },
                Expr::Binary { .. } => format!("write `!({text})`"),
                _ => format!("write `!{text}`"),
            },
            None if positive => "write the condition itself".to_string(),
            None => "write `!` before the condition".to_string(),
        };
        self.warnings.push(
            Diagnostic::warning(
                "a comparison with `true` or `false` is written without it",
                span,
            )
            .with_help(help),
        );
    }

    fn check_field_access(&mut self, base: &Expr, field: &str, optional: bool, span: Span) -> Ty {
        let raw_base = self.check_expr(base, None);
        let resolved_base = self.resolve(&raw_base);

        let (unwrapped, wrap_opt) = if optional {
            match resolved_base {
                Ty::Option(inner) => (*inner, true),
                Ty::Result(ok_ty, err_ty) => {
                    // `res?.field` on `Result<T, E>` means `(res?).field`!
                    self.env.try_chain_spans.insert(span);
                    if !self.in_test {
                        let ret = self.resolve(&self.current_ret);
                        match ret {
                            Ty::Result(_, fn_err) => {
                                self.unify(&fn_err, &err_ty, span);
                            }
                            _ => {
                                self.diagnostics.push(Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "cannot use `?` on `Result` in function `{}` returning `{}`",
                                        self.current_fn_name,
                                        ret.display()
                                    ),
                                    span,
                                ));
                            }
                        }
                    }
                    (*ok_ty, false)
                }
                Ty::Error => return Ty::Error,
                other => {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "`?.` requires an optional `T?` or `Result<T, E>` receiver, found `{}`",
                            other.display()
                        ),
                        base.span(),
                    ));
                    (other, true)
                }
            }
        } else {
            (resolved_base, false)
        };

        let field_ty = match self.resolve(&unwrapped) {
            Ty::Struct { name, args } => {
                if let Some(s_info) = self.env.structs.get(&name).cloned() {
                    let mut mapping = HashMap::new();
                    for (tp, arg) in s_info.type_params.iter().zip(args.iter()) {
                        mapping.insert(tp.clone(), arg.clone());
                    }
                    if let Some(f_info) = s_info.fields.iter().find(|f| f.name == field) {
                        self.report_private_field(&name, f_info, span);
                        self.instantiate(&f_info.ty, &mapping)
                    } else {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!("struct `{name}` has no field `{field}`"),
                            span,
                        ));
                        Ty::Error
                    }
                } else {
                    Ty::Error
                }
            }
            Ty::Json => Ty::Option(Box::new(Ty::Json)),
            Ty::Error => Ty::Error,
            other => {
                let mut diagnostic = Diagnostic::error(
                    "typeck",
                    format!("type `{}` has no field `{field}`", other.display()),
                    span,
                );
                if field == "length" && matches!(other, Ty::List(_) | Ty::Map(_, _) | Ty::String) {
                    let value = expr_text(base).unwrap_or_else(|| "value".to_string());
                    diagnostic = diagnostic.with_help(format!("write `{value}.len()`"));
                }
                self.diagnostics.push(diagnostic);
                Ty::Error
            }
        };

        if wrap_opt {
            match field_ty {
                Ty::Option(_) | Ty::Error => field_ty,
                other => Ty::Option(Box::new(other)),
            }
        } else {
            field_ty
        }
    }

    fn check_call(
        &mut self,
        callee: &Expr,
        type_args: &[TypeExpr],
        args: &[CallArg],
        expected: Option<&Ty>,
        span: Span,
    ) -> Ty {
        // Built-in constructors & helpers: `Some(v)`, `Ok(v)`, `Err(e)`, `print`, `println`, `assert`, `assert_eq`, `concurrent`
        if let Expr::Ident(name, _) = callee {
            match name.as_str() {
                name if !BUILTIN_FUNCTIONS.contains(&name)
                    && !BUILTIN_CONSTRUCTORS.contains(&name) => {}
                "Some" => {
                    if args.len() != 1 {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            "`Some(v)` expects 1 argument",
                            span,
                        ));
                        return Ty::Option(Box::new(Ty::Error));
                    }
                    let exp_inner = expected.and_then(|e| match self.resolve(e) {
                        Ty::Option(t) => Some(*t),
                        _ => None,
                    });
                    let inner = self.check_expr(&args[0].value, exp_inner.as_ref());
                    return Ty::Option(Box::new(inner));
                }
                "Ok" => {
                    if args.len() != 1 {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            "`Ok(v)` expects 1 argument",
                            span,
                        ));
                        return Ty::Result(Box::new(Ty::Error), Box::new(Ty::Error));
                    }
                    let (exp_ok, exp_err) = match expected.map(|e| self.resolve(e)) {
                        Some(Ty::Result(ok, err)) => (Some(*ok), *err),
                        _ => (None, self.fresh_var()),
                    };
                    let ok_ty = self.check_expr(&args[0].value, exp_ok.as_ref());
                    return Ty::Result(Box::new(ok_ty), Box::new(exp_err));
                }
                "Err" => {
                    if args.len() != 1 {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            "`Err(e)` expects 1 argument",
                            span,
                        ));
                        return Ty::Result(Box::new(Ty::Error), Box::new(Ty::Error));
                    }
                    let (exp_ok, exp_err) = match expected.map(|e| self.resolve(e)) {
                        Some(Ty::Result(ok, err)) => (*ok, Some(*err)),
                        _ => (self.fresh_var(), None),
                    };
                    let err_ty = self.check_expr(&args[0].value, exp_err.as_ref());
                    return Ty::Result(Box::new(exp_ok), Box::new(err_ty));
                }
                "print" | "println" => {
                    self.check_print_arguments(name, args, span);
                    return Ty::Unit;
                }
                "assert" => {
                    if args.len() != 1 {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            "`assert(cond)` expects 1 boolean argument",
                            span,
                        ));
                        return Ty::Unit;
                    }
                    let c = self.check_expr(&args[0].value, Some(&Ty::Bool));
                    self.unify(&Ty::Bool, &c, args[0].span);
                    return Ty::Unit;
                }
                "skip" => {
                    if args.len() != 1 {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "`skip(reason)` expects 1 argument, the reason as a `String`",
                                span,
                            )
                            .with_help("write `skip(\"needs a network\")`"),
                        );
                        return Ty::Never;
                    }
                    let reason = self.check_expr(&args[0].value, Some(&Ty::String));
                    self.unify(&Ty::String, &reason, args[0].span);
                    if !self.in_test {
                        self.diagnostics.push(
                            Diagnostic::error("typeck", "`skip` is written inside a `test`", span)
                                .with_help(
                                    "a test that cannot run here calls `skip(\"reason\")`; a function decides with an `if` and returns",
                                ),
                        );
                    }
                    return Ty::Never;
                }
                "assert_eq" => {
                    if args.len() != 2 {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            "`assert_eq(left, right)` expects 2 arguments",
                            span,
                        ));
                        return Ty::Unit;
                    }
                    let l = self.check_expr(&args[0].value, None);
                    let r = self.check_expr(&args[1].value, Some(&l));
                    self.unify(&l, &r, span);
                    return Ty::Unit;
                }
                "fuzz" => {
                    let Expr::Ident(_, name_span) = callee else {
                        return Ty::Error;
                    };
                    return self.check_fuzz(args, span, *name_span);
                }
                "concurrent_each" => {
                    return self.check_concurrent_each(args, span);
                }
                "concurrent" => {
                    if args.len() < 2 {
                        let help = match args.first().map(|arg| call_text(&arg.value)) {
                            Some(Some(text)) => format!("call it directly: `{text}`"),
                            Some(None) => "call it directly, without `concurrent`".to_string(),
                            None => "remove the call".to_string(),
                        };
                        self.diagnostics.push(
                            Diagnostic::error(
                                "typeck",
                                "`concurrent` runs two or more calls",
                                span,
                            )
                            .with_help(help),
                        );
                    }
                    let too_few = args.len() < 2;
                    let mut out_tys = Vec::new();
                    for a in args {
                        let f_ty = self.check_expr(&a.value, None);
                        match self.resolve(&f_ty) {
                            Ty::Fn { params, ret, caps } => {
                                if !params.is_empty() {
                                    self.diagnostics.push(Diagnostic::error(
                                        "typeck",
                                        "closures passed to `concurrent(...)` must take 0 arguments",
                                        a.span,
                                    ));
                                }
                                for c in caps {
                                    self.require_capability(&c, a.span);
                                }
                                out_tys.push(*ret);
                            }
                            other => {
                                self.env.concurrent_thunk_spans.insert(a.span);
                                out_tys.push(other);
                            }
                        }
                    }
                    if too_few {
                        return Ty::Error;
                    }
                    return Ty::Tuple(out_tys);
                }
                _ => {}
            }

            // Named function call with support for generic type args + default params + named args!
            if let Some(fn_info) = self.env.functions.get(name).cloned() {
                return self.check_fn_info_call(
                    &fn_info,
                    &callee_text(callee),
                    type_args,
                    args,
                    span,
                );
            }

            // A struct is built with braces: `Point { x: 1, y: 2 }`, never like a call.
            if let Some(s_info) = self.env.structs.get(name).cloned() {
                let mut mapping = HashMap::new();
                for (i, tp) in s_info.type_params.iter().enumerate() {
                    let t = type_args
                        .get(i)
                        .map(|te| self.lower_type_expr(te, &[]))
                        .unwrap_or_else(|| self.fresh_var());
                    mapping.insert(tp.clone(), t);
                }
                let mut provided: Vec<String> = Vec::new();
                let mut written: Vec<String> = Vec::new();
                for (i, arg) in args.iter().enumerate() {
                    let target_field = if let Some(label) = &arg.label {
                        s_info.fields.iter().find(|f| &f.name == label)
                    } else {
                        s_info.fields.get(i)
                    };
                    let value = expr_text(&arg.value).unwrap_or_else(|| "...".to_string());
                    if let Some(field) = target_field {
                        provided.push(field.name.clone());
                        written.push(format!("{}: {value}", field.name));
                        let expected_field = self.instantiate(&field.ty, &mapping);
                        let actual = self.check_expr(&arg.value, Some(&expected_field));
                        self.unify_value(&expected_field, &actual, &arg.value, arg.span);
                    } else {
                        self.check_expr(&arg.value, None);
                    }
                }
                written.extend(
                    s_info
                        .fields
                        .iter()
                        .filter(|f| !f.has_default && !provided.contains(&f.name))
                        .map(|f| format!("{}: ...", f.name)),
                );
                self.named_arguments_reported.insert(span);
                let braces = if written.is_empty() {
                    format!("{name} {{}}")
                } else {
                    format!("{name} {{ {} }}", written.join(", "))
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        "a struct value is built with braces, not like a call",
                        span,
                    )
                    .with_help(format!("write `{braces}`")),
                );
                let resolved_args = s_info
                    .type_params
                    .iter()
                    .map(|tp| mapping.get(tp).cloned().unwrap_or(Ty::Error))
                    .collect();
                return Ty::Struct {
                    name: name.clone(),
                    args: resolved_args,
                };
            }
        }

        if let Expr::Ident(name, name_span) = callee
            && name == "format"
            && self.lookup_local(name).is_none()
        {
            self.diagnostics.push(
                Diagnostic::error("typeck", "RustScript has no `format` function", *name_span)
                    .with_help(
                        "build text with string interpolation instead: `\"total: ${total}\"` (any expression goes into `${...}`)",
                    ),
            );
            for arg in args {
                self.check_expr(&arg.value, None);
            }
            return Ty::String;
        }

        // Enum tuple variant call: `Enum::Variant(a, b)`
        if let Expr::Path(segs, _) = callee
            && segs.len() == 2
        {
            let e_name = &segs[0];
            let v_name = &segs[1];
            if let Some(e_info) = self.env.enums.get(e_name).cloned()
                && let Some(VariantInfo::Tuple(v_tys)) = e_info.variants.get(v_name).cloned()
            {
                let mut mapping = HashMap::new();
                let mut resolved_args = Vec::new();
                for (i, tp) in e_info.type_params.iter().enumerate() {
                    let t = type_args
                        .get(i)
                        .map(|te| self.lower_type_expr(te, &[]))
                        .unwrap_or_else(|| self.fresh_var());
                    mapping.insert(tp.clone(), t.clone());
                    resolved_args.push(t);
                }
                if args.len() != v_tys.len() {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "`{e_name}::{v_name}` expects {}, found {}",
                            expected_arguments(v_tys.len(), v_tys.len()),
                            args.len()
                        ),
                        span,
                    ));
                }
                for (a, vt) in args.iter().zip(v_tys.iter()) {
                    let exp_t = self.instantiate(vt, &mapping);
                    let act_t = self.check_expr(&a.value, Some(&exp_t));
                    self.unify_value(&exp_t, &act_t, &a.value, a.span);
                }
                return Ty::Enum {
                    name: e_name.clone(),
                    args: resolved_args,
                };
            }
            if let Some(e_info) = self.env.enums.get(e_name).cloned()
                && matches!(e_info.variants.get(v_name), Some(VariantInfo::Unit))
            {
                for arg in args {
                    self.check_expr(&arg.value, None);
                }
                self.named_arguments_reported.insert(span);
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        "a variant without data is written without `()`",
                        span,
                    )
                    .with_help(format!("write `{e_name}::{v_name}`")),
                );
                return Ty::Enum {
                    name: e_name.clone(),
                    args: e_info.type_params.iter().map(|_| Ty::Error).collect(),
                };
            }
            let declared = self.is_declared_name(e_name);
            if !declared && let Some(help) = empty_literal_help(e_name, v_name) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{e_name}::{v_name}()` is not used in RustScript"),
                        span,
                    )
                    .with_help(help),
                );
                return Ty::Error;
            }
            if let Some(e_info) = self.env.enums.get(e_name).cloned()
                && let Some(VariantInfo::Struct(v_fields)) = e_info.variants.get(v_name)
            {
                let written: Vec<String> = v_fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| {
                        let value = args
                            .iter()
                            .find(|arg| arg.label.as_deref() == Some(field.name.as_str()))
                            .or_else(|| args.get(index).filter(|arg| arg.label.is_none()))
                            .and_then(|arg| expr_text(&arg.value))
                            .unwrap_or_else(|| "...".to_string());
                        format!("{}: {value}", field.name)
                    })
                    .collect();
                for arg in args {
                    self.check_expr(&arg.value, None);
                }
                self.named_arguments_reported.insert(span);
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{e_name}::{v_name}` has named fields and is built with braces"),
                        span,
                    )
                    .with_help(format!(
                        "write `{e_name}::{v_name} {{ {} }}`",
                        written.join(", ")
                    )),
                );
                return Ty::Enum {
                    name: e_name.clone(),
                    args: e_info.type_params.iter().map(|_| Ty::Error).collect(),
                };
            }
            let self_method = self
                .env
                .methods
                .get(&(e_name.clone(), v_name.clone()))
                .is_some_and(|info| info.receiver != Receiver::None);
            let hint = match (e_name.as_str(), v_name.as_str()) {
                _ if self_method => {
                    let texts: Option<Vec<String>> =
                        args.iter().map(|arg| condition_text(&arg.value)).collect();
                    match texts.as_deref() {
                        Some([receiver, rest @ ..]) => format!(
                            "call it on a value: `{receiver}.{v_name}({})`",
                            rest.join(", ")
                        ),
                        _ => format!("call it on a value: `value.{v_name}()`"),
                    }
                }
                ("List", "from") => {
                    "use `[...]` directly instead of `List::from([...])`".to_string()
                }

                (t, m) => rust_type_help(t).filter(|_| !declared).unwrap_or_else(|| {
                    format!("use `.` instead of `::` for static calls (`{t}.{m}(...)`)")
                }),
            };
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{e_name}::{v_name}` is not an enum variant"),
                    span,
                )
                .with_help(hint),
            );
            return Ty::Error;
        }

        // First-class closure / function value call
        let callee_ty = self.check_expr(callee, None);
        match self.resolve(&callee_ty) {
            Ty::Fn { params, ret, caps } => {
                for c in &caps {
                    self.require_capability(c, span);
                }
                if args.len() != params.len() {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "function expects {}, found {}",
                            expected_arguments(params.len(), params.len()),
                            args.len()
                        ),
                        span,
                    ));
                }
                for (a, p) in args.iter().zip(params.iter()) {
                    let act = self.check_expr(&a.value, Some(p));
                    self.unify_value(p, &act, &a.value, a.span);
                }
                *ret
            }
            Ty::Error => Ty::Error,
            other => {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!("cannot call non-function of type `{}`", other.display()),
                    span,
                ));
                Ty::Error
            }
        }
    }

    /// `concurrent_each(items, limit, fn(item) { ... })`: the function called
    /// for every element, at most `limit` calls at a time, its results a
    /// list in the order of the elements. The effects of the function are
    /// required of the caller, as for `concurrent`.
    fn check_concurrent_each(&mut self, args: &[CallArg], span: Span) -> Ty {
        let [items, limit, work] = args else {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!(
                        "`concurrent_each` takes the items, a limit and a function, found {}",
                        expected_arguments(args.len(), args.len())
                    ),
                    span,
                )
                .with_help("call it as `concurrent_each(items, 4, fn(item) { ... })`"),
            );
            for arg in args {
                self.check_expr(&arg.value, None);
            }
            return Ty::Error;
        };
        let items_ty = self.check_expr(&items.value, None);
        let elem = match self.resolve(&items_ty) {
            Ty::List(elem) => *elem,
            Ty::Error => Ty::Error,
            other => {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!(
                        "`concurrent_each` runs a call for each element of a `List`, found `{}`",
                        other.display()
                    ),
                    items.span,
                ));
                Ty::Error
            }
        };
        let limit_ty = self.check_expr(&limit.value, Some(&Ty::Int));
        self.unify_value(&Ty::Int, &limit_ty, &limit.value, limit.span);
        if let Expr::Int(value, _) = &limit.value
            && *value < 1
        {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    "`concurrent_each` runs at least one call at a time",
                    limit.span,
                )
                .with_help("give a limit of 1 or more, such as the number of connections to use"),
            );
        }
        let expected = Ty::Fn {
            params: vec![elem.clone()],
            ret: Box::new(self.fresh_var()),
            caps: BTreeSet::new(),
        };
        let work_ty = self.check_expr(&work.value, Some(&expected));
        match self.resolve(&work_ty) {
            Ty::Fn { params, ret, caps } => {
                if params.len() != 1 {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        "the function passed to `concurrent_each` takes one element",
                        work.span,
                    ));
                } else {
                    self.unify(&params[0], &elem, work.span);
                }
                for c in caps {
                    self.require_capability(&c, work.span);
                }
                Ty::List(ret)
            }
            Ty::Error => Ty::Error,
            other => {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!(
                        "`concurrent_each` needs a function of one element, found `{}`",
                        other.display()
                    ),
                    work.span,
                ));
                Ty::Error
            }
        }
    }

    /// `fuzz(seeds, fn(input) { ... })`, only inside a `test`: `check` is
    /// called with every seed, and under `rsc test --fuzz` with inputs made
    /// from them. The inputs are `Bytes` or `String`.
    fn check_fuzz(&mut self, args: &[CallArg], span: Span, name_span: Span) -> Ty {
        if !self.in_test {
            self.diagnostics.push(
                Diagnostic::error("typeck", "`fuzz` is written inside a `test`", span).with_help(
                    "write `test \"parse\" { fuzz([\"seed\"], fn(text) { ... }) }`; `rsc test --fuzz parse` tries inputs made from the seeds",
                ),
            );
        }
        let [seeds, check] = args else {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!(
                        "`fuzz` takes the seeds and a function, found {}",
                        expected_arguments(args.len(), args.len())
                    ),
                    span,
                )
                .with_help("call it as `fuzz([\"seed\"], fn(text) { ... })`"),
            );
            for arg in args {
                self.check_expr(&arg.value, None);
            }
            return Ty::Unit;
        };
        let seeds_ty = self.check_expr(&seeds.value, None);
        let elem = match self.resolve(&seeds_ty) {
            Ty::List(elem) => *elem,
            Ty::Error => Ty::Error,
            other => {
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!(
                        "`fuzz` takes its seeds as a `List`, found `{}`",
                        other.display()
                    ),
                    seeds.span,
                ));
                Ty::Error
            }
        };
        let expected = Ty::Fn {
            params: vec![elem.clone()],
            ret: Box::new(self.fresh_var()),
            caps: BTreeSet::new(),
        };
        let check_ty = self.check_expr(&check.value, Some(&expected));
        match self.resolve(&check_ty) {
            Ty::Fn { params, caps, .. } => {
                if params.len() == 1 {
                    self.unify(&params[0], &elem, check.span);
                } else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        "the function passed to `fuzz` takes one input",
                        check.span,
                    ));
                }
                for c in caps {
                    self.require_capability(&c, check.span);
                }
            }
            Ty::Error => {}
            other => self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!(
                    "`fuzz` needs a function of one input, found `{}`",
                    other.display()
                ),
                check.span,
            )),
        }
        match self.resolve(&elem) {
            input @ (Ty::Bytes | Ty::String) => {
                self.env.fuzz_inputs.insert(name_span, input);
            }
            Ty::Error => {}
            other => {
                let found = match other {
                    Ty::Var(_) => "an input of unknown type".to_string(),
                    other => format!("`{}`", other.display()),
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`fuzz` tries inputs of type `Bytes` or `String`, found {found}"),
                        seeds.span,
                    )
                    .with_help(
                        "fuzz the text or bytes a value is read from, as in `fuzz([\"42\"], fn(text) { ... })`, and parse it inside the function",
                    ),
                );
            }
        }
        Ty::Unit
    }

    /// `println` and `print` take exactly one `String`; a value that is not
    /// one goes into text by interpolation.
    fn check_print_arguments(&mut self, name: &str, args: &[CallArg], span: Span) {
        let [arg] = args else {
            let parts: Option<Vec<String>> = args
                .iter()
                .map(|arg| match &arg.value {
                    Expr::String(text, _) if !text.contains(['"', '\\', '\n', '$']) => {
                        Some(text.clone())
                    }
                    value => condition_text(value).map(|text| format!("${{{text}}}")),
                })
                .collect();
            let help = match parts {
                Some(parts) => format!("write `{name}(\"{}\")`", parts.join(" ")),
                None => format!("write `{name}(\"${{first}} ${{second}}\")`"),
            };
            for arg in args {
                self.check_expr(&arg.value, None);
            }
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{name}` takes exactly one `String`"),
                    span,
                )
                .with_help(help),
            );
            return;
        };
        let found = self.check_expr(&arg.value, Some(&Ty::String));
        match self.resolve(&found) {
            Ty::String | Ty::Error | Ty::Never => {}
            Ty::Var(_) => {
                self.unify(&Ty::String, &found, arg.span);
            }
            other => {
                let help = match condition_text(&arg.value) {
                    Some(text) => format!("write `{name}(\"${{{text}}}\")`"),
                    None => format!("write `{name}(\"${{value}}\")`"),
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{name}` takes a `String`, found `{}`", other.display()),
                        arg.span,
                    )
                    .with_help(help),
                );
            }
        }
    }

    fn check_fn_info_call(
        &mut self,
        fn_info: &FnInfo,
        callee: &str,
        type_args: &[TypeExpr],
        args: &[CallArg],
        span: Span,
    ) -> Ty {
        self.check_fn_info_call_mapped(fn_info, callee, type_args, args, span, false)
            .0
    }

    /// [`Self::check_fn_info_call`], with the type of each type parameter.
    fn check_fn_info_call_mapped(
        &mut self,
        fn_info: &FnInfo,
        callee: &str,
        type_args: &[TypeExpr],
        args: &[CallArg],
        span: Span,
        native: bool,
    ) -> (Ty, HashMap<String, Ty>) {
        for c in &fn_info.caps {
            self.require_capability(c, span);
        }

        let mut mapping = HashMap::new();
        for (i, tp) in fn_info.type_params.iter().enumerate() {
            let t = type_args
                .get(i)
                .map(|te| self.lower_type_expr(te, &[]))
                .unwrap_or_else(|| self.fresh_var());
            mapping.insert(tp.clone(), t);
        }

        let min_args = fn_info.params.iter().filter(|p| !p.has_default).count();
        let max_args = fn_info.params.len();
        if args.len() < min_args || args.len() > max_args {
            self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!(
                    "`{}` expects {}, found {}",
                    fn_info.name,
                    expected_arguments(min_args, max_args),
                    args.len()
                ),
                span,
            ));
        }

        self.advise_for_instead_of_a_list_function(fn_info, args, span);
        self.report_named_arguments(callee, &fn_info.params, args, span);

        for (arg, p) in args.iter().zip(&fn_info.params) {
            let exp_t = self.instantiate(&p.ty, &mapping);
            if native {
                self.check_argument_of_native_call(&exp_t, arg);
            } else {
                let act_t = self.check_expr(&arg.value, Some(&exp_t));
                self.unify_value(&exp_t, &act_t, &arg.value, arg.span);
            }
        }

        self.check_call_requirements(fn_info, None, args, span);
        self.require_bounds(fn_info, &mapping, &fn_info.name, BoundSite::Call, span);

        (self.instantiate(&fn_info.ret, &mapping), mapping)
    }

    fn report_named_method_arguments(
        &mut self,
        receiver: &Expr,
        method: &str,
        params: &[ParamInfo],
        args: &[CallArg],
        span: Span,
    ) {
        let callee = self.method_callee_text(receiver, method);
        self.report_named_arguments(&callee, params, args, span);
    }

    /// How a method call is written: a function of a module is `module::name`.
    fn method_callee_text(&self, receiver: &Expr, method: &str) -> String {
        let receiver_text = expr_text(receiver).unwrap_or_else(|| "...".to_string());
        let is_module = matches!(receiver, Expr::Ident(name, _)
            if self.lookup_local(name).is_none() && name.starts_with(|c: char| c.is_ascii_lowercase()));
        let separator = if is_module { "::" } else { "." };
        format!("{receiver_text}{separator}{method}")
    }

    /// An argument is passed by position: a named one is one error whose
    /// help writes the call in the order of the declaration.
    fn report_named_arguments(
        &mut self,
        callee: &str,
        params: &[ParamInfo],
        args: &[CallArg],
        span: Span,
    ) {
        if args.iter().all(|arg| arg.label.is_none()) || !self.named_arguments_reported.insert(span)
        {
            return;
        }
        let mut slots: Vec<Option<String>> = vec![None; params.len()];
        let mut spare: Vec<String> = Vec::new();
        for (index, arg) in args.iter().enumerate() {
            let text = condition_text(&arg.value).unwrap_or_else(|| "...".to_string());
            let slot = match &arg.label {
                Some(label) => params.iter().position(|param| &param.name == label),
                None => Some(index),
            };
            match slot.filter(|at| *at < slots.len()) {
                Some(at) => slots[at] = Some(text),
                None => spare.push(text),
            }
        }
        while slots.last().is_some_and(Option::is_none) {
            slots.pop();
        }
        let mut written: Vec<String> = slots
            .into_iter()
            .map(|slot| slot.unwrap_or_else(|| "...".to_string()))
            .collect();
        written.extend(spare);
        self.diagnostics.push(
            Diagnostic::error("typeck", "arguments are passed by position", span)
                .with_help(format!("write `{callee}({})`", written.join(", "))),
        );
    }

    /// The named arguments of a call that no check of a declaration saw: a
    /// closure, a function type, a built-in.
    fn report_named_arguments_left(&mut self, callee: &str, args: &[CallArg], span: Span) {
        if args.iter().any(|arg| arg.label.is_some())
            && !self.named_arguments_reported.contains(&span)
        {
            self.report_named_arguments(callee, &[], args, span);
        }
    }

    fn is_extension_impl(&self, imp: &ImplDecl) -> bool {
        is_extendable_type(&imp.target)
            && !self.env.structs.contains_key(&imp.target)
            && !self.env.enums.contains_key(&imp.target)
    }

    /// The `impl` of a built-in type: its methods become extension methods
    /// of the module that declares them.
    fn register_extensions(&mut self, imp: &ImplDecl) {
        let Some(target) = self.extension_target(imp) else {
            return;
        };
        let is_std = imp.module.starts_with("std/");
        let declared: Vec<(&FnSig, bool)> = imp
            .methods
            .iter()
            .map(|method| (&method.sig, false))
            .chain(imp.native.iter().map(|sig| (sig, true)))
            .collect();
        for (sig, is_native) in declared {
            if is_native && !is_std {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("method `{}` has no body", sig.name),
                        sig.span,
                    )
                    .with_help("only the standard modules declare methods the VM provides"),
                );
                continue;
            }
            if sig.receiver == Receiver::None {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "`{}` adds no method to `{}`: it has no `self`",
                            sig.name, imp.target
                        ),
                        sig.span,
                    )
                    .with_help(
                        "an extension method takes `self` first, as in `fn shout(self) -> String`",
                    ),
                );
                continue;
            }
            if sig.receiver == Receiver::MutSelf {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("method `{}` cannot change its receiver", sig.name),
                        sig.span,
                    )
                    .with_help(
                        "an extension method returns the new value: write `self` without `mut`",
                    ),
                );
                continue;
            }
            let base =
                extendable_self_type(&imp.target, &target).and_then(|ty| builtin_methods(&ty));
            if base.is_some_and(|methods| methods.contains(&sig.name.as_str())) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "`{}` is a method of `{}` in the base language: a module cannot declare it again",
                            sig.name, imp.target
                        ),
                        sig.span,
                    )
                    .with_help("give the method another name"),
                );
                continue;
            }
            let key = (imp.target.clone(), sig.name.clone());
            let clash = self
                .env
                .extensions
                .get(&key)
                .into_iter()
                .flatten()
                .filter(|known| known.module == imp.module)
                .find(|known| extension_targets_overlap(&known.target, &target))
                .map(|known| known.target.clone());
            if let Some(known_target) = clash {
                let written = target_text(&imp.target, &target);
                let known_written = target_text(&imp.target, &known_target);
                let message = if written == known_written {
                    format!("`{}` is declared twice for `{}`", sig.name, imp.target)
                } else {
                    format!(
                        "`{}` is declared for overlapping types `{known_written}` and `{written}`",
                        sig.name
                    )
                };
                self.diagnostics.push(
                    Diagnostic::error("typeck", message, sig.span)
                        .with_help(DUPLICATE_DEFINITION_HELP),
                );
                continue;
            }
            let info = self.lower_fn_sig(sig, &imp.type_params, &imp.bounds);
            self.env
                .extensions
                .entry(key)
                .or_default()
                .push(ExtensionInfo {
                    module: imp.module.clone(),
                    is_pub: sig.is_pub,
                    is_native,
                    impl_arity: imp.type_params.len(),
                    target: target.clone(),
                    owner: extension_owner(imp),
                    info,
                });
        }
    }

    fn check_extension_bodies(&mut self, imp: &ImplDecl) {
        let owner = extension_owner(imp);
        for method in &imp.methods {
            let key = (imp.target.clone(), method.sig.name.clone());
            let Some((info, target)) = self
                .env
                .extensions
                .get(&key)
                .and_then(|all| all.iter().find(|known| known.owner == owner))
                .map(|known| (known.info.clone(), known.target.clone()))
            else {
                continue;
            };
            let Some(self_ty) = extendable_self_type(&imp.target, &target) else {
                continue;
            };
            if imp.target == "List" {
                let mut with_list = info.clone();
                with_list.params.insert(
                    0,
                    ParamInfo {
                        name: "self".to_string(),
                        ty: Ty::List(Box::new(Ty::Error)),
                        has_default: false,
                        default_expr: None,
                    },
                );
                self.advise_for_instead_of_defining_a_list_function(method, &with_list);
            }
            self.check_fn_decl(method, &info, Some((self_ty, method.sig.receiver)));
        }
        for sig in &imp.native {
            let key = (imp.target.clone(), sig.name.clone());
            let Some((info, target)) = self
                .env
                .extensions
                .get(&key)
                .and_then(|all| all.iter().find(|known| known.owner == owner))
                .map(|known| (known.info.clone(), known.target.clone()))
            else {
                continue;
            };
            if let Some(self_ty) = extendable_self_type(&imp.target, &target) {
                self.check_native_requirements(sig, &info, self_ty);
            }
        }
    }

    /// The type arguments an `impl` of a built-in type is for, written with
    /// its type parameters; an error says what is wrong with the `impl`.
    fn extension_target(&mut self, imp: &ImplDecl) -> Option<Vec<Ty>> {
        let arity = EXTENDABLE_TYPES
            .iter()
            .find(|(name, _)| *name == imp.target)
            .map_or(0, |(_, arity)| *arity);
        if imp.target_args.is_empty() {
            if imp.type_params.len() == arity {
                return Some(imp.type_params.iter().cloned().map(Ty::Param).collect());
            }
            let written = if arity == 0 {
                format!("impl {}", imp.target)
            } else {
                let params: Vec<&str> = ["T", "K", "V"]
                    .into_iter()
                    .skip(usize::from(arity == 2))
                    .take(arity)
                    .collect();
                format!("impl<{}> {}", params.join(", "), imp.target)
            };
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!(
                        "`impl {}` needs {} type parameter(s), found {}",
                        imp.target,
                        arity,
                        imp.type_params.len()
                    ),
                    imp.span,
                )
                .with_help(format!(
                    "write `{written}`: the type parameters stand for the type arguments of `{}`",
                    imp.target
                )),
            );
            return None;
        }
        if imp.target_args.len() != arity {
            self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!(
                    "`impl {}` needs {} type argument(s), found {}",
                    imp.target,
                    arity,
                    imp.target_args.len()
                ),
                imp.span,
            ));
            return None;
        }
        Some(
            imp.target_args
                .iter()
                .map(|arg| self.lower_type_expr(arg, &imp.type_params))
                .collect(),
        )
    }

    /// Whether the type argument `actual` of a receiver is what `pattern`
    /// asks for; a type parameter of the `impl` takes any type, the same one
    /// everywhere it is written. A type that is not known yet fits a type
    /// parameter only.
    fn matches_extension_target(
        &self,
        pattern: &Ty,
        actual: &Ty,
        bound: &mut HashMap<String, Ty>,
    ) -> bool {
        let actual = self.resolve(actual);
        let all = |this: &Self, pairs: Vec<(&Ty, &Ty)>, bound: &mut HashMap<String, Ty>| {
            pairs
                .into_iter()
                .all(|(pattern, actual)| this.matches_extension_target(pattern, actual, bound))
        };
        match (pattern, &actual) {
            (Ty::Param(name), _) => match bound.get(name) {
                Some(previous) => self.resolve(previous) == actual,
                None => {
                    bound.insert(name.clone(), actual);
                    true
                }
            },
            (Ty::List(p), Ty::List(a)) | (Ty::Option(p), Ty::Option(a)) => {
                self.matches_extension_target(p, a, bound)
            }
            (Ty::Map(pk, pv), Ty::Map(ak, av)) | (Ty::Result(pk, pv), Ty::Result(ak, av)) => {
                all(self, vec![(pk, ak), (pv, av)], bound)
            }
            (Ty::Tuple(p), Ty::Tuple(a)) if p.len() == a.len() => {
                all(self, p.iter().zip(a.iter()).collect(), bound)
            }
            (Ty::Struct { name: pn, args: pa }, Ty::Struct { name: an, args: aa })
            | (Ty::Enum { name: pn, args: pa }, Ty::Enum { name: an, args: aa })
                if pn == an && pa.len() == aa.len() =>
            {
                all(self, pa.iter().zip(aa.iter()).collect(), bound)
            }
            _ => *pattern == actual,
        }
    }

    /// The extension methods of `name` on `type_name` that the file of
    /// `span` can use.
    fn visible_extensions(&self, type_name: &str, method: &str, span: Span) -> Vec<ExtensionInfo> {
        let scope = self.extension_scopes.files.get(&span.file_id);
        self.env
            .extensions
            .get(&(type_name.to_string(), method.to_string()))
            .map(|all| {
                all.iter()
                    .filter(|known| match scope {
                        Some(scope) => {
                            known.module == scope.own
                                || (known.is_pub && scope.imported.contains(&known.module))
                        }
                        None => true,
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn check_extension_method(
        &mut self,
        receiver_expr: &Expr,
        recv_ty: &Ty,
        method: &str,
        type_args: &[TypeExpr],
        args: &[CallArg],
        span: Span,
    ) -> Option<Ty> {
        let type_name = extendable_type_name(recv_ty)?;
        let visible = self.visible_extensions(type_name, method, span);
        if visible.is_empty() {
            return None;
        }
        let receiver_args: Vec<Ty> = match recv_ty {
            Ty::List(elem) => vec![*elem.clone()],
            Ty::Map(key, value) => vec![*key.clone(), *value.clone()],
            _ => Vec::new(),
        };
        let mut matching: Vec<(ExtensionInfo, HashMap<String, Ty>)> = Vec::new();
        for known in &visible {
            let mut bound = HashMap::new();
            let fits = known.target.len() == receiver_args.len()
                && known
                    .target
                    .iter()
                    .zip(&receiver_args)
                    .all(|(pattern, actual)| {
                        self.matches_extension_target(pattern, actual, &mut bound)
                    });
            if fits {
                matching.push((known.clone(), bound));
            }
        }
        let (found, mut bound) = match matching.as_slice() {
            [] => {
                for arg in args {
                    self.check_expr(&arg.value, None);
                }
                let mut declared: Vec<String> = Vec::new();
                for known in &visible {
                    let written = target_text(type_name, &known.target);
                    if !declared.contains(&written) {
                        declared.push(written);
                    }
                }
                let declared: Vec<String> =
                    declared.iter().map(|text| format!("`{text}`")).collect();
                let declared = match declared.as_slice() {
                    [only] => only.clone(),
                    [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                    [] => String::new(),
                };
                let actual = self.resolve(recv_ty).display();
                self.diagnostics.push(Diagnostic::error(
                    "typeck",
                    format!("`{method}` is a method of {declared}, not of `{actual}`"),
                    span,
                ));
                return Some(Ty::Error);
            }
            [only] => only.clone(),
            [(first, _), (second, _), ..] => {
                for arg in args {
                    self.check_expr(&arg.value, None);
                }
                let named = |module: &str| {
                    if module.is_empty() {
                        "the root module".to_string()
                    } else {
                        format!("`{module}`")
                    }
                };
                let help = match (first.module.is_empty(), second.module.is_empty()) {
                    (true, false) | (false, true) => {
                        let imported = if first.module.is_empty() {
                            &second.module
                        } else {
                            &first.module
                        };
                        format!(
                            "rename `{method}` in the root module, or remove the line `use {imported}`"
                        )
                    }
                    _ => "remove the `use` line of one of the two modules".to_string(),
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!(
                            "`{method}` of `{type_name}` comes from both {} and {}",
                            named(&first.module),
                            named(&second.module)
                        ),
                        span,
                    )
                    .with_help(help),
                );
                return Some(Ty::Error);
            }
        };
        let m_info = &found.info;
        let mut mapping = HashMap::new();
        for (i, tp) in m_info.type_params.iter().enumerate() {
            let t = if i < found.impl_arity {
                bound.remove(tp).unwrap_or_else(|| self.fresh_var())
            } else {
                type_args
                    .get(i - found.impl_arity)
                    .map(|te| self.lower_type_expr(te, &[]))
                    .unwrap_or_else(|| self.fresh_var())
            };
            mapping.insert(tp.clone(), t);
        }
        for c in &m_info.caps {
            self.require_capability(c, span);
        }
        if matches!(recv_ty, Ty::List(_)) {
            self.advise_extension_list_function(receiver_expr, m_info, args, span);
        }
        let min_args = m_info.params.iter().filter(|p| !p.has_default).count();
        let max_args = m_info.params.len();
        if args.len() < min_args || args.len() > max_args {
            self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!(
                    "method `{type_name}.{method}` expects {}, found {}",
                    expected_arguments(min_args, max_args),
                    args.len()
                ),
                span,
            ));
        }
        self.report_named_method_arguments(receiver_expr, method, &m_info.params, args, span);
        for (a, p) in args.iter().zip(&m_info.params) {
            let exp_t = self.instantiate(&p.ty, &mapping);
            if found.is_native {
                self.check_argument_of_native_call(&exp_t, a);
            } else {
                let act_t = self.check_expr(&a.value, Some(&exp_t));
                self.unify_value(&exp_t, &act_t, &a.value, a.span);
            }
        }
        self.check_call_requirements(m_info, Some(receiver_expr), args, span);
        if found.is_native {
            self.record_method_defaults(m_info, args, span);
        }
        let ret = self.instantiate(&m_info.ret, &mapping);
        self.require_bounds(m_info, &mapping, method, BoundSite::MethodCall, span);
        if found.is_native && !m_info.requires.is_empty() {
            self.env.guarded_native_calls.insert(
                span,
                ExtensionCall {
                    module: found.module.clone(),
                    type_name: type_name.to_string(),
                    method: method.to_string(),
                    owner: found.owner.clone(),
                },
            );
        }
        if !found.is_native {
            self.env.extension_calls.insert(
                span,
                ExtensionCall {
                    module: found.module.clone(),
                    type_name: type_name.to_string(),
                    method: method.to_string(),
                    owner: found.owner.clone(),
                },
            );
        }
        Some(ret)
    }

    /// The `map` or `filter` method that a module adds to a list: `for` is
    /// the usual way to change a list.
    fn advise_extension_list_function(
        &mut self,
        receiver_expr: &Expr,
        info: &FnInfo,
        args: &[CallArg],
        span: Span,
    ) {
        let mut with_list = info.clone();
        with_list.params.insert(
            0,
            ParamInfo {
                name: "self".to_string(),
                ty: Ty::List(Box::new(Ty::Error)),
                has_default: false,
                default_expr: None,
            },
        );
        let mut with_receiver = vec![CallArg {
            label: None,
            value: receiver_expr.clone(),
            span: receiver_expr.span(),
        }];
        with_receiver.extend(args.iter().cloned());
        self.advise_for_instead_of_a_list_function(&with_list, &with_receiver, span);
    }

    /// Whether some module adds a method of this name to `String`.
    fn has_text_method(&self, method: &str) -> bool {
        self.env
            .extensions
            .contains_key(&("String".to_string(), method.to_string()))
            || self
                .extension_scopes
                .standard_methods
                .iter()
                .any(|(_, ty, name)| ty == "String" && name == method)
    }

    /// The base methods of the type and the extension methods this file can use.
    fn methods_with_extensions(&self, ty: &Ty, span: Span) -> Vec<String> {
        let mut methods = self.methods_of(ty);
        if let Some(type_name) = extendable_type_name(ty) {
            let mut added: Vec<String> = self
                .env
                .extensions
                .keys()
                .filter(|(owner, _)| owner == type_name)
                .map(|(_, method)| method.clone())
                .filter(|method| !self.visible_extensions(type_name, method, span).is_empty())
                .collect();
            methods.append(&mut added);
            methods.sort();
            methods.dedup();
        }
        methods
    }

    /// Whether the only extension methods of this name are declared without
    /// `pub` in another module.
    fn hides_private_extension(&self, recv_ty: &Ty, method: &str, span: Span) -> bool {
        let Some(type_name) = extendable_type_name(recv_ty) else {
            return false;
        };
        let own = self.module_of(span);
        let mut declared = self
            .env
            .extensions
            .get(&(type_name.to_string(), method.to_string()))
            .into_iter()
            .flatten()
            .filter(|known| !known.module.is_empty() && Some(&known.module) != own.as_ref())
            .peekable();
        declared.peek().is_some() && declared.all(|known| !known.is_pub)
    }

    /// Where a method that the type does not have in this file comes from.
    fn extension_hint(&self, recv_ty: &Ty, method: &str, span: Span) -> Option<String> {
        let type_name = extendable_type_name(recv_ty)?;
        let own = self
            .extension_scopes
            .files
            .get(&span.file_id)
            .map(|scope| scope.own.as_str());
        let declared = self
            .env
            .extensions
            .get(&(type_name.to_string(), method.to_string()))
            .into_iter()
            .flatten();
        for known in declared {
            if known.module.is_empty() || Some(known.module.as_str()) == own {
                continue;
            }
            if !known.is_pub {
                return None;
            }
            return Some(format!(
                "`{method}` comes from `{}`: add `use {}`",
                known.module, known.module
            ));
        }
        self.extension_scopes
            .standard_methods
            .iter()
            .find(|(_, ty, name)| ty == type_name && name == method)
            .map(|(module, _, _)| format!("`{method}` comes from `{module}`: add `use {module}`"))
    }

    #[allow(clippy::too_many_arguments)]
    fn check_method_call(
        &mut self,
        receiver: &Expr,
        method: &str,
        optional: bool,
        type_args: &[TypeExpr],
        args: &[CallArg],
        _expected: Option<&Ty>,
        span: Span,
    ) -> Ty {
        // 1. Static / Associated Type & Capability Calls: `Int.parse(s)`, `Decimal.from_int(n)`, `Sql.query<T>(...)`
        if !optional
            && let Expr::Ident(type_or_cap, _) = receiver
            && self.lookup_local(type_or_cap).is_none()
        {
            let builtin_statics = builtin_static_methods(type_or_cap);
            if builtin_statics.is_some_and(|statics| statics.contains(&method))
                && let Some(static_ty) =
                    self.try_check_builtin_static(type_or_cap, method, type_args, args, span)
            {
                return static_ty;
            }
            if let Some(cap_methods) = self.env.capabilities.get(type_or_cap).cloned() {
                if let Some(m_info) = cap_methods.get(method) {
                    let callee = self.method_callee_text(receiver, method);
                    let (returned, mapping) = self
                        .check_fn_info_call_mapped(m_info, &callee, type_args, args, span, true);
                    if !m_info.type_params.is_empty() {
                        let types = m_info
                            .type_params
                            .iter()
                            .map(|param| mapping.get(param).cloned().unwrap_or(Ty::Error))
                            .collect();
                        // The leaf decodes into a type the answer names and no
                        // argument brings: `R` of `post_json`, not `T` of
                        // `transaction`, whose closure gives it.
                        let decoded = m_info
                            .type_params
                            .iter()
                            .map(|param| {
                                mentions_param(&m_info.ret, param)
                                    && !m_info
                                        .params
                                        .iter()
                                        .any(|arg| mentions_param(&arg.ty, param))
                            })
                            .collect();
                        self.pending_type_args.push(PendingTypeArgs {
                            span,
                            callee,
                            types,
                            decoded,
                            args: args.iter().map(|arg| arg_text(&arg.value)).collect(),
                        });
                    }
                    if type_or_cap == "Sql"
                        && matches!(method, "query" | "query_optional")
                        && m_info.type_params.len() == 1
                    {
                        self.pending_sql_rows.push((returned.clone(), span));
                    }
                    return returned;
                } else {
                    let mut available: Vec<String> = cap_methods.keys().cloned().collect();
                    available.sort();
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!("capability `{type_or_cap}` has no method `{method}`"),
                            span,
                        )
                        .with_help(available_methods_help(
                            type_or_cap,
                            method,
                            &available,
                        )),
                    );
                    return Ty::Error;
                }
            }
            if let Some(m_info) = self
                .env
                .methods
                .get(&(type_or_cap.clone(), method.to_string()))
                .cloned()
                && m_info.receiver == Receiver::None
            {
                self.report_private_method(type_or_cap, method, span);
                return self.check_fn_info_call(
                    &m_info,
                    &self.method_callee_text(receiver, method),
                    type_args,
                    args,
                    span,
                );
            }
            if !self.is_declared_name(type_or_cap)
                && let Some(help) = empty_literal_help(type_or_cap, method)
            {
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{type_or_cap}.{method}()` is not used in RustScript"),
                        span,
                    )
                    .with_help(help),
                );
                return Ty::Error;
            }
            if builtin_statics.is_some()
                || self.env.structs.contains_key(type_or_cap)
                || self.env.enums.contains_key(type_or_cap)
            {
                return self.report_no_static_method(type_or_cap, method, span);
            }
            if STD_FUNCTION_MODULES.contains(&type_or_cap.as_str())
                && !self.env.functions.contains_key(type_or_cap)
            {
                for arg in args {
                    self.check_expr(&arg.value, None);
                }
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        format!("`{type_or_cap}` is a module: its functions are called with `::`"),
                        span,
                    )
                    .with_help(format!(
                        "write `{type_or_cap}::{method}(...)`; `use std/{type_or_cap}` imports the module"
                    )),
                );
                return Ty::Error;
            }
        }

        // 2. Instance Methods (with `?.` optional chaining support!)
        let changes_element = !optional
            && self
                .place_type_of(receiver)
                .is_some_and(|ty| self.method_changes_receiver(&ty, method));
        if changes_element {
            self.place_chain = true;
        }
        let raw_recv = self.check_expr(receiver, None);
        let resolved_recv = self.resolve(&raw_recv);
        let (unwrapped, wrap_opt) = if optional {
            match resolved_recv {
                Ty::Option(inner) => (*inner, true),
                Ty::Result(ok_ty, err_ty) => {
                    self.env.try_chain_spans.insert(span);
                    if !self.in_test {
                        let ret = self.resolve(&self.current_ret);
                        if let Ty::Result(_, fn_err) = ret {
                            self.unify(&fn_err, &err_ty, span);
                        }
                    }
                    (*ok_ty, false)
                }
                Ty::Error => return Ty::Error,
                other => {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "`?.` requires an optional `T?` or `Result<T, E>` receiver, found `{}`",
                            other.display()
                        ),
                        receiver.span(),
                    ));
                    (other, true)
                }
            }
        } else {
            (resolved_recv, false)
        };

        let chain_wrapper = match (optional, wrap_opt) {
            (false, _) => None,
            (true, true) => Some("Some"),
            (true, false) => Some("Ok"),
        };
        let ret_ty = self.check_instance_method(
            receiver,
            &unwrapped,
            method,
            chain_wrapper,
            type_args,
            args,
            span,
        );
        if wrap_opt {
            match ret_ty {
                Ty::Option(_) | Ty::Error => ret_ty,
                other => Ty::Option(Box::new(other)),
            }
        } else {
            ret_ty
        }
    }

    fn try_check_builtin_static(
        &mut self,
        target: &str,
        method: &str,
        type_args: &[TypeExpr],
        args: &[CallArg],
        span: Span,
    ) -> Option<Ty> {
        match (target, method) {
            ("Int", "parse") => {
                self.expect_optional_arg_types("Int.parse", args, &[Ty::String], &[Ty::Int], span);
                self.check_base_literal("Int.parse", args.get(1));
                Some(Ty::Option(Box::new(Ty::Int)))
            }
            ("Bool", "parse") => {
                self.expect_arg_types("Bool.parse", args, &[Ty::String], span);
                Some(Ty::Option(Box::new(Ty::Bool)))
            }
            ("Float", "parse") => {
                self.expect_arg_types("Float.parse", args, &[Ty::String], span);
                Some(Ty::Option(Box::new(Ty::Float)))
            }
            ("Decimal", "parse") => {
                self.expect_arg_types("Decimal.parse", args, &[Ty::String], span);
                Some(Ty::Option(Box::new(Ty::Decimal)))
            }
            ("Decimal", "from_int") => {
                self.expect_arg_types("Decimal.from_int", args, &[Ty::Int], span);
                if let [arg] = args
                    && arg.label.is_none()
                    && let Some(number) = integer_literal_text(&arg.value)
                {
                    self.warnings.push(
                        Diagnostic::warning(
                            format!("`Decimal.from_int({number})` is written `{number}d`"),
                            span,
                        )
                        .with_help(format!("write `{number}d`"))
                        .with_fix(span, format!("{number}d")),
                    );
                }
                Some(Ty::Decimal)
            }
            ("BigInt", "parse") => {
                self.expect_optional_arg_types(
                    "BigInt.parse",
                    args,
                    &[Ty::String],
                    &[Ty::Int],
                    span,
                );
                self.check_base_literal("BigInt.parse", args.get(1));
                Some(Ty::Option(Box::new(Ty::BigInt)))
            }
            ("BigInt", "from_int") => {
                self.expect_arg_types("BigInt.from_int", args, &[Ty::Int], span);
                Some(Ty::BigInt)
            }
            ("Int", "from_decimal") => {
                self.expect_arg_types("Int.from_decimal", args, &[Ty::Decimal], span);
                Some(Ty::Int)
            }
            ("Int", "from_float") => {
                self.expect_arg_types("Int.from_float", args, &[Ty::Float], span);
                Some(Ty::Int)
            }
            ("Float", "from_int") => {
                self.expect_arg_types("Float.from_int", args, &[Ty::Int], span);
                Some(Ty::Float)
            }
            ("Float", "from_decimal") => {
                self.expect_arg_types("Float.from_decimal", args, &[Ty::Decimal], span);
                Some(Ty::Float)
            }
            ("Bytes", "from_utf8") => {
                self.expect_arg_types("Bytes.from_utf8", args, &[Ty::String], span);
                Some(Ty::Bytes)
            }
            ("Bytes", "from_int") => {
                self.expect_optional_arg_types(
                    "Bytes.from_int",
                    args,
                    &[Ty::Int, Ty::Int],
                    &[Ty::Bool],
                    span,
                );
                self.check_byte_size_literal("Bytes.from_int", args.get(1));
                Some(Ty::Bytes)
            }
            ("Bytes", "from_varint" | "from_uvarint") => {
                self.expect_arg_types(&format!("Bytes.{method}"), args, &[Ty::Int], span);
                Some(Ty::Bytes)
            }
            (
                "Bytes",
                "from_base32"
                | "from_base32_hex"
                | "from_base64"
                | "from_base64_url"
                | "from_hex"
                | "from_quoted_printable",
            ) => {
                self.expect_arg_types(&format!("Bytes.{method}"), args, &[Ty::String], span);
                Some(Ty::Option(Box::new(Ty::Bytes)))
            }
            ("String", "from_code_points") => {
                self.expect_arg_types(
                    "String.from_code_points",
                    args,
                    &[Ty::List(Box::new(Ty::Int))],
                    span,
                );
                Some(Ty::Option(Box::new(Ty::String)))
            }
            ("DateTime", "parse") => {
                self.expect_optional_arg_types(
                    "DateTime.parse",
                    args,
                    &[Ty::String],
                    &[Ty::String, Ty::Zone],
                    span,
                );
                self.check_layout_argument(args.get(1), true);
                Some(Ty::Option(Box::new(Ty::DateTime)))
            }
            ("Date", "parse") => {
                self.expect_optional_arg_types(
                    "Date.parse",
                    args,
                    &[Ty::String],
                    &[Ty::String],
                    span,
                );
                self.check_layout_argument(args.get(1), true);
                Some(Ty::Option(Box::new(Ty::Date)))
            }
            ("Date", "from_parts") => {
                self.expect_arg_types("Date.from_parts", args, &[Ty::Int, Ty::Int, Ty::Int], span);
                Some(Ty::Option(Box::new(Ty::Date)))
            }
            ("Duration", "hours" | "minutes" | "seconds" | "ms" | "micros" | "nanos") => {
                self.expect_arg_types(&format!("Duration.{method}"), args, &[Ty::Int], span);
                Some(Ty::Duration)
            }
            ("Duration", "parse") => {
                self.expect_arg_types("Duration.parse", args, &[Ty::String], span);
                Some(Ty::Option(Box::new(Ty::Duration)))
            }
            ("Zone", "named") => {
                self.expect_arg_types("Zone.named", args, &[Ty::String], span);
                Some(Ty::Option(Box::new(Ty::Zone)))
            }
            ("Zone", "utc") => {
                self.expect_arg_types("Zone.utc", args, &[], span);
                Some(Ty::Zone)
            }
            ("DateTime", "from_unix") => {
                self.expect_arg_types("DateTime.from_unix", args, &[Ty::Int], span);
                Some(Ty::DateTime)
            }
            (JSON_FUNCTIONS, "encode") => {
                if args.is_empty() || args.len() > 2 {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        "`json::encode(value, indent = \"\")` expects 1 or 2 arguments",
                        span,
                    ));
                } else {
                    self.check_expr(&args[0].value, None);
                    if let Some(indent) = args.get(1) {
                        let act = self.check_expr(&indent.value, Some(&Ty::String));
                        self.unify_value(&Ty::String, &act, &indent.value, indent.span);
                    }
                }
                Some(Ty::String)
            }
            (JSON_FUNCTIONS, "decode") => {
                self.expect_arg_types("json::decode", args, &[Ty::String], span);
                let target_ty = type_args
                    .first()
                    .map(|te| self.lower_type_expr(te, &[]))
                    .unwrap_or_else(|| self.fresh_var());
                self.pending_type_args.push(PendingTypeArgs {
                    span,
                    callee: "json::decode".to_string(),
                    types: vec![target_ty.clone()],
                    decoded: vec![true],
                    args: args.iter().map(|arg| arg_text(&arg.value)).collect(),
                });
                Some(Ty::Result(Box::new(target_ty), Box::new(std_error_ty())))
            }
            (JSON_FUNCTIONS, "parse") => {
                self.expect_arg_types("json::parse", args, &[Ty::String], span);
                Some(Ty::Result(Box::new(Ty::Json), Box::new(std_error_ty())))
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_instance_method(
        &mut self,
        receiver_expr: &Expr,
        recv_ty: &Ty,
        method: &str,
        chain_wrapper: Option<&'static str>,
        type_args: &[TypeExpr],
        args: &[CallArg],
        span: Span,
    ) -> Ty {
        let resolved = self.resolve(recv_ty);
        if method == "clone" && args.is_empty() && !self.declares_method(&resolved, method) {
            let help = match expr_text(receiver_expr) {
                Some(text) => format!("write `{text}`"),
                None => "write the value without `.clone()`".to_string(),
            };
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    "`clone` does nothing: values are copied when they are changed",
                    span,
                )
                .with_help(help),
            );
            return resolved;
        }
        if builtin_methods(&resolved).is_some_and(|methods| !methods.contains(&method)) {
            if let Some(ty) =
                self.check_extension_method(receiver_expr, &resolved, method, type_args, args, span)
            {
                return ty;
            }
            return self.report_no_method(receiver_expr, &resolved, method, args, span);
        }
        match (&resolved, method) {
            (Ty::Error, _) => Ty::Error,

            (
                ordered @ (Ty::Int
                | Ty::Float
                | Ty::Decimal
                | Ty::BigInt
                | Ty::Duration
                | Ty::String
                | Ty::Date
                | Ty::DateTime),
                "min" | "max" | "compare",
            ) => {
                let ordered = ordered.clone();
                self.expect_arg_types(method, args, std::slice::from_ref(&ordered), span);
                if method == "compare" {
                    Ty::Int
                } else {
                    ordered
                }
            }
            (Ty::Int, "abs") => {
                self.expect_arg_types("abs", args, &[], span);
                Ty::Int
            }
            (Ty::Int, "wrapping_add" | "wrapping_sub" | "wrapping_mul") => {
                self.expect_arg_types(method, args, &[Ty::Int], span);
                Ty::Int
            }
            (Ty::Int, "to_base") => {
                self.expect_arg_types("to_base", args, &[Ty::Int], span);
                self.check_base_literal("to_base", args.first());
                Ty::String
            }
            (Ty::Float, "abs") => {
                self.expect_arg_types("abs", args, &[], span);
                Ty::Float
            }
            (Ty::Decimal, "abs") => {
                self.expect_arg_types("abs", args, &[], span);
                Ty::Decimal
            }
            (Ty::Float, "to_fixed" | "to_exponential") => {
                self.expect_arg_types(method, args, &[Ty::Int], span);
                if let [places] = args
                    && let Some(digits) = int_literal(&places.value)
                    && !(0..=MAX_FLOAT_DIGITS).contains(&digits)
                {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!(
                                "`{method}` needs a number of fractional digits from 0 to {MAX_FLOAT_DIGITS}, found `{digits}`"
                            ),
                            places.span,
                        )
                        .with_help(format!("`{method}(2)` writes two fractional digits")),
                    );
                }
                Ty::String
            }
            (Ty::Float, "ceil" | "floor" | "round") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Int
            }
            (Ty::Decimal, "ceil" | "floor") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Int
            }
            (Ty::Decimal, "round") => {
                let amount = expr_text(receiver_expr).unwrap_or_else(|| "amount".to_string());
                if args.is_empty() {
                    self.diagnostics.push(
                        Diagnostic::error("typeck", "`round` expects 1 argument, found 0", span)
                            .with_help(format!(
                                "say how many fractional digits to keep: `{amount}.round(2)`, or `{amount}.round(0)` for none (`Int.from_decimal({amount}.round(0))` is the nearest `Int`)"
                            )),
                    );
                } else {
                    self.expect_arg_types("round", args, &[Ty::Int], span);
                }
                if let [places] = args
                    && let Some(digits) = int_literal(&places.value)
                    && !(0..=18).contains(&digits)
                {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            format!(
                                "`round` needs a number of fractional digits from 0 to 18, found `{digits}`"
                            ),
                            places.span,
                        )
                        .with_help(format!(
                            "`{amount}.round(2)` keeps two fractional digits, `{amount}.round(0)` none"
                        )),
                    );
                }
                Ty::Decimal
            }

            // String methods
            (Ty::String, "len") => {
                self.expect_arg_types("len", args, &[], span);
                Ty::Int
            }
            // Bytes, DateTime, Html
            (Ty::Bytes, "len") => {
                self.expect_arg_types("len", args, &[], span);
                Ty::Int
            }
            (Ty::Bytes, "to_utf8") => {
                self.expect_arg_types("to_utf8", args, &[], span);
                Ty::String
            }
            (Ty::Bytes, "contains" | "ends_with" | "starts_with") => {
                self.expect_arg_types(method, args, &[Ty::Bytes], span);
                Ty::Bool
            }
            (Ty::Bytes, "index_of" | "last_index_of") => {
                self.expect_arg_types(method, args, &[Ty::Bytes], span);
                Ty::Option(Box::new(Ty::Int))
            }
            (Ty::Bytes, "slice") => {
                self.expect_optional_arg_types(method, args, &[Ty::Int], &[Ty::Int], span);
                Ty::Bytes
            }
            (Ty::Bytes, "split") => {
                self.expect_arg_types(method, args, &[Ty::Bytes], span);
                Ty::List(Box::new(Ty::Bytes))
            }
            (Ty::Bytes, "is_utf8") => {
                self.expect_arg_types("is_utf8", args, &[], span);
                Ty::Bool
            }
            (Ty::Bytes, "to_base32" | "to_base32_hex" | "to_base64" | "to_base64_url") => {
                self.expect_optional_arg_types(method, args, &[], &[Ty::Bool], span);
                Ty::String
            }
            (Ty::Bytes, "read_int" | "read_uint") => {
                self.expect_optional_arg_types(
                    method,
                    args,
                    &[Ty::Int, Ty::Int],
                    &[Ty::Bool],
                    span,
                );
                self.check_byte_size_literal(method, args.get(1));
                Ty::Option(Box::new(Ty::Int))
            }
            (Ty::Bytes, "read_varint" | "read_uvarint") => {
                self.expect_arg_types(method, args, &[Ty::Int], span);
                Ty::Option(Box::new(Ty::Tuple(vec![Ty::Int, Ty::Int])))
            }
            (Ty::Bytes, "to_hex" | "to_quoted_printable") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::String
            }
            (Ty::DateTime, "to_iso") => {
                self.expect_arg_types("to_iso", args, &[], span);
                Ty::String
            }
            (Ty::DateTime, "unix") => {
                self.expect_arg_types("unix", args, &[], span);
                Ty::Int
            }
            (Ty::DateTime, "hour" | "minute" | "second") => {
                self.expect_optional_arg_types(method, args, &[], &[Ty::Zone], span);
                Ty::Int
            }
            (Ty::DateTime, "nanosecond") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Int
            }
            (Ty::DateTime, "date") => {
                self.expect_optional_arg_types(method, args, &[], &[Ty::Zone], span);
                Ty::Date
            }
            (Ty::DateTime, "add_years" | "add_months" | "add_days") => {
                self.expect_optional_arg_types(method, args, &[Ty::Int], &[Ty::Zone], span);
                Ty::DateTime
            }
            (Ty::DateTime, "truncate" | "round") => {
                self.expect_arg_types(method, args, &[Ty::Duration], span);
                Ty::DateTime
            }
            (Ty::DateTime, "format") => {
                self.expect_optional_arg_types(method, args, &[Ty::String], &[Ty::Zone], span);
                self.check_layout_argument(args.first(), false);
                Ty::String
            }
            (Ty::Date, "year" | "month" | "day" | "weekday" | "year_day") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Int
            }
            (Ty::Date, "iso_week") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Tuple(vec![Ty::Int, Ty::Int])
            }
            (Ty::Date, "add_years" | "add_months" | "add_days") => {
                self.expect_arg_types(method, args, &[Ty::Int], span);
                Ty::Date
            }
            (Ty::Date, "days_until") => {
                self.expect_arg_types(method, args, &[Ty::Date], span);
                Ty::Int
            }
            (Ty::Date, "at") => {
                self.expect_optional_arg_types(
                    method,
                    args,
                    &[Ty::Int, Ty::Int, Ty::Int],
                    &[Ty::Zone],
                    span,
                );
                Ty::DateTime
            }
            (Ty::Date, "format") => {
                self.expect_arg_types(method, args, &[Ty::String], span);
                self.check_layout_argument(args.first(), false);
                Ty::String
            }
            (Ty::Duration, "hours" | "minutes" | "seconds" | "ms" | "micros" | "nanos") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Int
            }
            (Ty::Duration, "abs") => {
                self.expect_arg_types(method, args, &[], span);
                Ty::Duration
            }
            (Ty::Duration, "truncate" | "round") => {
                self.expect_arg_types(method, args, &[Ty::Duration], span);
                Ty::Duration
            }
            (Ty::Zone, "offset") => {
                self.expect_arg_types(method, args, &[Ty::DateTime], span);
                Ty::Duration
            }
            (Ty::Html, "render") => {
                self.expect_arg_types("render", args, &[], span);
                Ty::String
            }

            // List<T> methods
            (Ty::List(_), "len") => {
                self.expect_arg_types("len", args, &[], span);
                Ty::Int
            }
            (Ty::List(elem), "push") => {
                self.check_changed_receiver(receiver_expr, method, args, chain_wrapper);
                self.expect_arg_types("push", args, &[*elem.clone()], span);
                Ty::Unit
            }
            (Ty::List(elem), "pop") => {
                self.check_changed_receiver(receiver_expr, method, args, chain_wrapper);
                self.expect_arg_types("pop", args, &[], span);
                Ty::Option(elem.clone())
            }
            // Map<K, V> methods
            (Ty::Map(_, _), "len") => {
                self.expect_arg_types("len", args, &[], span);
                Ty::Int
            }
            (Ty::Map(k, v), "remove") => {
                self.check_changed_receiver(receiver_expr, method, args, chain_wrapper);
                self.expect_arg_types("remove", args, &[*k.clone()], span);
                if let Some(arg) = args.first() {
                    self.require_comparable(k, arg.span);
                }
                Ty::Option(v.clone())
            }

            // Interface dynamic dispatch (`mailer.send(...)`)
            (Ty::Interface { name, args: t_args }, _) => {
                if let Some(iface_info) = self.env.interfaces.get(name).cloned() {
                    if let Some(m_info) = iface_info.methods.get(method).cloned() {
                        if m_info.receiver == Receiver::MutSelf {
                            self.check_changed_receiver(receiver_expr, method, args, chain_wrapper);
                        }
                        let mut mapping = HashMap::new();
                        for (i, tp) in iface_info.type_params.iter().enumerate() {
                            let t = t_args.get(i).cloned().unwrap_or_else(|| self.fresh_var());
                            mapping.insert(tp.clone(), t);
                        }
                        for c in &m_info.caps {
                            self.require_capability(c, span);
                        }
                        self.advise_for_instead_of_a_list_function(&m_info, args, span);
                        let min_args = m_info.params.iter().filter(|p| !p.has_default).count();
                        let max_args = m_info.params.len();
                        if args.len() < min_args || args.len() > max_args {
                            self.diagnostics.push(Diagnostic::error(
                                "typeck",
                                format!(
                                    "interface method `{name}.{method}` expects {}, found {}",
                                    expected_arguments(min_args, max_args),
                                    args.len()
                                ),
                                span,
                            ));
                        }
                        self.report_named_method_arguments(
                            receiver_expr,
                            method,
                            &m_info.params,
                            args,
                            span,
                        );
                        for (a, p) in args.iter().zip(&m_info.params) {
                            let exp_t = self.instantiate(&p.ty, &mapping);
                            let act_t = self.check_expr(&a.value, Some(&exp_t));
                            self.unify_value(&exp_t, &act_t, &a.value, a.span);
                        }
                        self.check_call_requirements(&m_info, Some(receiver_expr), args, span);
                        self.record_method_defaults(&m_info, args, span);
                        self.instantiate(&m_info.ret, &mapping)
                    } else {
                        self.report_no_method(receiver_expr, &resolved, method, args, span)
                    }
                } else {
                    Ty::Error
                }
            }

            // User-defined `impl` methods on `struct` and `enum`
            (Ty::Struct { name, args: t_args }, _) | (Ty::Enum { name, args: t_args }, _) => {
                if let Some(m_info) = self
                    .env
                    .methods
                    .get(&(name.clone(), method.to_string()))
                    .cloned()
                {
                    self.report_private_method(name, method, span);
                    if m_info.receiver == Receiver::MutSelf {
                        self.check_changed_receiver(receiver_expr, method, args, chain_wrapper);
                    }
                    let mut mapping = HashMap::new();
                    for (i, tp) in m_info.type_params.iter().enumerate() {
                        let t = t_args
                            .get(i)
                            .cloned()
                            .or_else(|| type_args.get(i).map(|te| self.lower_type_expr(te, &[])))
                            .unwrap_or_else(|| self.fresh_var());
                        mapping.insert(tp.clone(), t);
                    }
                    for c in &m_info.caps {
                        self.require_capability(c, span);
                    }
                    self.require_bounds(&m_info, &mapping, method, BoundSite::MethodCall, span);
                    self.advise_for_instead_of_a_list_function(&m_info, args, span);
                    let min_args = m_info.params.iter().filter(|p| !p.has_default).count();
                    let max_args = m_info.params.len();
                    if args.len() < min_args || args.len() > max_args {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!(
                                "method `{name}.{method}` expects {}, found {}",
                                expected_arguments(min_args, max_args),
                                args.len()
                            ),
                            span,
                        ));
                    }
                    self.report_named_method_arguments(
                        receiver_expr,
                        method,
                        &m_info.params,
                        args,
                        span,
                    );
                    for (a, p) in args.iter().zip(&m_info.params) {
                        let exp_t = self.instantiate(&p.ty, &mapping);
                        let act_t = self.check_expr(&a.value, Some(&exp_t));
                        self.unify_value(&exp_t, &act_t, &a.value, a.span);
                    }
                    self.check_call_requirements(&m_info, Some(receiver_expr), args, span);
                    self.record_method_defaults(&m_info, args, span);
                    self.instantiate(&m_info.ret, &mapping)
                } else {
                    self.report_no_method(receiver_expr, &resolved, method, args, span)
                }
            }

            // A built-in method that `builtin_methods` lists but no arm above checks.
            (_, _) => self.report_no_method(receiver_expr, &resolved, method, args, span),
        }
    }

    /// A call that leaves out arguments gets the defaults of the signature
    /// it was checked against: for an interface value the interface's.
    fn record_method_defaults(&mut self, info: &FnInfo, args: &[CallArg], span: Span) {
        if args.len() < info.params.len() {
            self.env.method_defaults.insert(span, info.params.clone());
        }
    }

    /// Whether the program declares a method `method` on the type `ty`.
    fn declares_method(&self, ty: &Ty, method: &str) -> bool {
        match ty {
            Ty::Struct { name, .. } | Ty::Enum { name, .. } => self
                .env
                .methods
                .contains_key(&(name.clone(), method.to_string())),
            Ty::Interface { name, .. } => self
                .env
                .interfaces
                .get(name)
                .is_some_and(|interface| interface.methods.contains_key(method)),
            Ty::Param(_) | Ty::Dynamic | Ty::Var(_) | Ty::Error => true,
            _ => false,
        }
    }

    /// Whether the program declares something called `name`, so that it is
    /// not mistaken for the Rust type of the same name.
    fn is_declared_name(&self, name: &str) -> bool {
        self.env.structs.contains_key(name)
            || self.env.enums.contains_key(name)
            || self.env.interfaces.contains_key(name)
            || self.env.capabilities.contains_key(name)
            || self.env.functions.contains_key(name)
    }

    /// The instance methods of a type, sorted by name: the table for a
    /// built-in type, the `impl` blocks of a `struct` or `enum`, the
    /// declaration of an `interface`.
    fn methods_of(&self, ty: &Ty) -> Vec<String> {
        let mut methods: Vec<String> = match ty {
            Ty::Struct { name, .. } | Ty::Enum { name, .. } => self
                .env
                .methods
                .iter()
                .filter(|((type_name, _), info)| {
                    type_name == name && info.receiver != Receiver::None
                })
                .map(|((_, method), _)| method.clone())
                .collect(),
            Ty::Interface { name, .. } => self
                .env
                .interfaces
                .get(name)
                .map(|interface| interface.methods.keys().cloned().collect())
                .unwrap_or_default(),
            other => builtin_methods(other)
                .unwrap_or_default()
                .iter()
                .map(|method| method.to_string())
                .collect(),
        };
        methods.sort();
        methods
    }

    fn report_no_method(
        &mut self,
        receiver_expr: &Expr,
        recv_ty: &Ty,
        method: &str,
        args: &[CallArg],
        span: Span,
    ) -> Ty {
        let (message, type_name) = match recv_ty {
            Ty::Interface { name, .. } => (
                format!("interface `{name}` has no method `{method}`"),
                name.clone(),
            ),
            Ty::Struct { name, .. } | Ty::Enum { name, .. } => (
                format!("type `{name}` has no method `{method}`"),
                name.clone(),
            ),
            other => (
                format!("type `{}` has no method `{method}`", other.display()),
                other.display(),
            ),
        };
        if self.hides_private_extension(recv_ty, method, span) {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("method `{type_name}.{method}` is private to its module"),
                    span,
                )
                .with_help("add `pub` to the method"),
            );
            return Ty::Error;
        }
        let help = self
            .extension_hint(recv_ty, method, span)
            .or_else(|| self.method_hint(receiver_expr, recv_ty, method, args))
            .unwrap_or_else(|| {
                available_methods_help(
                    &type_name,
                    method,
                    &self.methods_with_extensions(recv_ty, span),
                )
            });
        self.diagnostics
            .push(Diagnostic::error("typeck", message, span).with_help(help));
        Ty::Error
    }

    /// What to write instead of a method that another language has and
    /// RustScript spells differently. `None` when there is nothing better to
    /// say than which methods the type has.
    fn method_hint(
        &self,
        receiver_expr: &Expr,
        recv_ty: &Ty,
        method: &str,
        args: &[CallArg],
    ) -> Option<String> {
        let receiver = expr_text(receiver_expr);
        let first_argument = args.first().and_then(|argument| expr_text(&argument.value));
        if matches!(recv_ty, Ty::List(_)) && is_list_function_name(method) {
            let items = receiver.as_deref().unwrap_or("items");
            return Some(format!("write `for x in {items} {{ ... }}`"));
        }
        if is_to_text_method(method)
            && let Some(help) = to_text_help(recv_ty, receiver.as_deref())
        {
            return Some(help);
        }
        match recv_ty {
            Ty::Html => {
                let receiver = receiver.unwrap_or_else(|| "page".to_string());
                Some(if STRING_METHODS.contains(&method) || self.has_text_method(method) {
                    format!(
                        "`render()` turns `Html` into its markup as a `String`, which has `{method}`: `{receiver}.render().{method}(...)` (text in the markup is HTML-escaped)"
                    )
                } else {
                    "`Html` has one method, `render()`, which returns its markup as a `String`"
                        .to_string()
                })
            }
            Ty::String => {
                let (target, fallback, also) = match method {
                    "to_int" | "parse" | "parse_int" | "to_i" | "to_i32" | "to_i64"
                    | "to_integer" | "as_int" | "to_number" | "to_num" | "int" => {
                        ("Int", "0", Some("Decimal"))
                    }
                    "to_decimal" | "parse_decimal" | "as_decimal" => ("Decimal", "0d", None),
                    "to_float" | "parse_float" | "to_f64" | "to_f32" | "as_float" => {
                        ("Float", "0.0", None)
                    }
                    _ => return None,
                };
                let text = receiver.unwrap_or_else(|| "text".to_string());
                let also = also
                    .map(|other| format!("; `{other}.parse({text})` does the same for a `{other}`"))
                    .unwrap_or_default();
                Some(format!(
                    "parse text with `{target}.parse({text})`: it returns `{target}?`, `None` when the text is not a number (`{target}.parse({text}) ?? {fallback}`, or `let Some(number) = {target}.parse({text}) else {{ return ... }}`){also}"
                ))
            }
            Ty::Int if bit_operator_of_method(method).is_some() => {
                let operator = bit_operator_of_method(method)?;
                if operator == "!" {
                    let value = receiver.unwrap_or_else(|| "n".to_string());
                    return Some(format!("flip every bit with the operator: `!{value}`"));
                }
                let value = receiver.unwrap_or_else(|| "a".to_string());
                let other = first_argument.unwrap_or_else(|| "b".to_string());
                Some(format!(
                    "the bits of an `Int` have operators: `{value} {operator} {other}`"
                ))
            }
            Ty::Option(_) => {
                let value = receiver.unwrap_or_else(|| "value".to_string());
                let fallback = first_argument.unwrap_or_else(|| "fallback".to_string());
                Some(match method {
                    "unwrap" | "expect" | "unwrap_or_default" | "unwrap_or_else" => format!(
                        "an optional is not unwrapped with a method: give a fallback with `{value} ?? fallback`, leave early with `let Some(x) = {value} else {{ return ... }}`, or pass `None` on with `{value}?` in a function that returns an optional"
                    ),
                    "unwrap_or" => format!(
                        "an optional has no methods: write the fallback as `{value} ?? {fallback}`"
                    ),
                    "is_some" => format!(
                        "an optional has no methods: test for a value with `{value} != None`"
                    ),
                    "is_none" => format!(
                        "an optional has no methods: test for no value with `{value} == None`"
                    ),
                    "ok_or" | "ok_or_else" => format!(
                        "an optional has no methods: turn `None` into an error with `let Some(x) = {value} else {{ return Err(...) }}`, or with `match {value} {{ Some(x) => Ok(x), None => Err(...) }}`"
                    ),
                    _ => format!(
                        "an optional has no methods: give a fallback with `{value} ?? fallback`, leave early with `let Some(x) = {value} else {{ return ... }}`, pass `None` on with `{value}?` in a function that returns an optional, reach into the value with `{value}?.field`, or handle both cases with `match {value} {{ Some(x) => ..., None => ... }}`"
                    ),
                })
            }
            Ty::Result(_, _) => {
                let value = receiver.unwrap_or_else(|| "value".to_string());
                let fallback = first_argument.unwrap_or_else(|| "fallback".to_string());
                Some(match method {
                    "unwrap" | "expect" | "unwrap_or_default" | "unwrap_or_else" => format!(
                        "a `Result` is not unwrapped with a method: pass the error on with `{value}?` (in a function that returns a `Result`, or in a `test`), or handle both cases with `match {value} {{ Ok(x) => ..., Err(error) => ... }}` or `let Ok(x) = {value} else {{ return ... }}`"
                    ),
                    "unwrap_or" => format!(
                        "a `Result` has no methods: write the fallback as `match {value} {{ Ok(x) => x, Err(_) => {fallback} }}`"
                    ),
                    "is_ok" => format!(
                        "a `Result` has no methods: test for success with `match {value} {{ Ok(_) => true, Err(_) => false }}`"
                    ),
                    "is_err" => format!(
                        "a `Result` has no methods: test for failure with `match {value} {{ Ok(_) => false, Err(_) => true }}`"
                    ),
                    _ => format!(
                        "a `Result` has no methods: pass the error on with `{value}?` (in a function that returns a `Result`, or in a `test`), or handle both cases with `match {value} {{ Ok(x) => ..., Err(error) => ... }}` or `let Ok(x) = {value} else {{ return ... }}`"
                    ),
                })
            }
            Ty::Map(_, _)
                if matches!(
                    method,
                    "get" | "get_or" | "get_or_default" | "get_or_else" | "lookup" | "fetch"
                ) =>
            {
                let map = receiver.unwrap_or_else(|| "map".to_string());
                let key = args
                    .first()
                    .and_then(|argument| key_text(&argument.value))
                    .unwrap_or_else(|| "key".to_string());
                Some(format!(
                    "a map is read with an index: `{map}[{key}]` is a `V?`, `None` when the key is missing (`{map}[{key}] ?? fallback`, or `let Some(value) = {map}[{key}] else {{ return ... }}`)"
                ))
            }
            Ty::Map(_, _) if matches!(method, "insert" | "set" | "put" | "add" | "entry") => {
                let map = receiver.unwrap_or_else(|| "map".to_string());
                let key = args
                    .first()
                    .and_then(|argument| key_text(&argument.value))
                    .unwrap_or_else(|| "key".to_string());
                let value = args
                    .get(1)
                    .and_then(|argument| key_text(&argument.value))
                    .unwrap_or_else(|| "value".to_string());
                Some(format!(
                    "a map is written with an index: `{map}[{key}] = {value}` adds the key or replaces its value (`{map}` must be a `var`)"
                ))
            }
            Ty::List(_) if matches!(method, "get" | "at" | "nth" | "get_or" | "fetch") => {
                let items = receiver.unwrap_or_else(|| "items".to_string());
                let index = first_argument.unwrap_or_else(|| "i".to_string());
                Some(format!(
                    "a list is read with an index: `{items}[{index}]` is a `T?`, `None` when the index is out of range (`{items}[{index}] ?? fallback`, or `let Some(item) = {items}[{index}] else {{ return ... }}`)"
                ))
            }
            Ty::List(_) if method == "step_by" => Some(
                "a range counts up by one from `start` to `end`: compute other values inside the loop, `for i in 0..n { let value = first + i * step ... }`"
                    .to_string(),
            ),
            Ty::List(_)
                if matches!(
                    method,
                    "iter" | "into_iter" | "iter_mut" | "collect" | "to_vec" | "cloned" | "copied"
                ) =>
            {
                let (items, item) = match receiver {
                    Some(list) if list == "entries" => (list, "entry"),
                    Some(list) => (list, "item"),
                    None => ("items".to_string(), "item"),
                };
                Some(format!(
                    "a list is used directly, with no `.iter()` before and no `.collect()` after: `for {item} in {items} {{ ... }}`"
                ))
            }
            Ty::List(_) if method == "enumerate" => {
                let items = receiver.unwrap_or_else(|| "items".to_string());
                Some(format!(
                    "a list has no `enumerate`: loop over its positions, `for i in 0..{items}.len() {{ let Some(entry) = {items}[i] else {{ continue }} ... }}`"
                ))
            }
            Ty::Map(_, _)
                if matches!(
                    method,
                    "iter" | "into_iter" | "iter_mut" | "entries" | "items" | "collect"
                ) =>
            {
                let map = receiver.unwrap_or_else(|| "map".to_string());
                Some(format!(
                    "a map is used directly: `for (key, value) in {map} {{ ... }}` visits every key with its value, in insertion order (`{map}.keys()` and `{map}.values()` are lists)"
                ))
            }
            Ty::Int if matches!(method, "to_decimal" | "as_decimal" | "into_decimal") => {
                Some(int_to_decimal_help(receiver_expr))
            }
            Ty::Int if matches!(method, "to_float" | "as_float" | "into_float" | "to_f64") => {
                let count = receiver.unwrap_or_else(|| "count".to_string());
                Some(format!(
                    "`{count}` is an `Int`, convert it with `Float.from_int({count})`"
                ))
            }
            Ty::Decimal => {
                let amount = receiver.unwrap_or_else(|| "amount".to_string());
                match method {
                    "to_int" | "as_int" | "into_int" | "to_i64" | "trunc" | "truncate" => {
                        Some(format!(
                            "`Int.from_decimal({amount})` cuts off the fraction; for the nearest `Int` round first: `Int.from_decimal({amount}.round(0))`"
                        ))
                    }
                    "to_float" | "as_float" | "into_float" | "to_f64" => Some(format!(
                        "`{amount}` is a `Decimal`, convert it with `Float.from_decimal({amount})`"
                    )),
                    "to_fixed" | "round_dp" | "round_to" | "quantize" | "with_scale"
                    | "set_scale" => {
                        let places = first_argument.unwrap_or_else(|| "2".to_string());
                        Some(format!(
                            "`{amount}.round({places})` rounds to {places} fractional digits and keeps them (`19.9d.round(2)` is `19.90`); put it into text with `\"${{{amount}.round({places})}}\"`"
                        ))
                    }
                    _ => None,
                }
            }
            Ty::Float => {
                let number = receiver.unwrap_or_else(|| "number".to_string());
                match method {
                    "to_int" | "as_int" | "into_int" | "to_i64" | "trunc" | "truncate" => {
                        Some(format!(
                            "`Int.from_float({number})` cuts off the fraction; `{number}.round()` is the nearest `Int`"
                        ))
                    }
                    "to_decimal" | "as_decimal" | "into_decimal" => {
                        Some(float_to_decimal_help(&number))
                    }
                    "round_to" => Some(format!(
                        "`{number}.to_fixed(2)` is the number as text with two fractional digits; only a `Decimal` keeps them as a number (`amount.round(2)`)"
                    )),
                    _ => None,
                }
            }
            Ty::Struct { name, .. } => {
                let is_field = self
                    .env
                    .structs
                    .get(name)
                    .is_some_and(|info| info.fields.iter().any(|field| field.name == method));
                let receiver = receiver.unwrap_or_else(|| "value".to_string());
                is_field.then(|| {
                    format!(
                        "`{method}` is a field of `{name}`, not a method: write `{receiver}.{method}` without `()`"
                    )
                })
            }
            _ => None,
        }
    }

    fn report_no_static_method(&mut self, type_name: &str, method: &str, span: Span) -> Ty {
        let mut statics: Vec<String> = match builtin_static_methods(type_name) {
            Some(statics) => statics.iter().map(|name| name.to_string()).collect(),
            None => self
                .env
                .methods
                .iter()
                .filter(|((owner, _), info)| owner == type_name && info.receiver == Receiver::None)
                .map(|((_, name), _)| name.clone())
                .collect(),
        };
        statics.sort();

        let is_variant = self
            .env
            .enums
            .get(type_name)
            .is_some_and(|info| info.variants.contains_key(method));
        let help = if is_variant {
            format!("an enum variant is written with `::`: `{type_name}::{method}`")
        } else if (type_name, method) == ("Decimal", "from_float") {
            float_to_decimal_help("value")
        } else {
            let listed: Vec<String> = statics
                .iter()
                .map(|name| format!("`{type_name}.{name}(...)`"))
                .collect();
            let list = match listed.len() {
                0 => format!("`{type_name}` has no static methods"),
                1 => format!("`{type_name}` has this static method: {}", listed[0]),
                _ => format!(
                    "`{type_name}` has these static methods: {}",
                    listed.join(", ")
                ),
            };
            let literal = match type_name {
                "List" => "; a list is written `[a, b]`, an empty one `[]`".to_string(),
                "Map" => "; a map is written `{key: value}`, an empty one `{}`".to_string(),
                "String" => {
                    "; text is written `\"...\"`, and a value becomes text with `\"${value}\"`"
                        .to_string()
                }
                _ if self.env.structs.contains_key(type_name) => {
                    format!("; a struct is built with `{type_name} {{ field: value }}`")
                }
                _ => String::new(),
            };
            match closest_method(method, &statics) {
                Some(closest) => {
                    format!("did you mean `{type_name}.{closest}(...)`? {list}{literal}")
                }
                None => format!("{list}{literal}"),
            }
        };
        self.diagnostics.push(
            Diagnostic::error(
                "typeck",
                format!("type `{type_name}` has no static method `{method}`"),
                span,
            )
            .with_help(help),
        );
        Ty::Error
    }

    /// A base written as a literal must be one `to_base` and `Int.parse`
    /// know, from 2 to 36; any other is checked when the call runs.
    fn check_byte_size_literal(&mut self, name: &str, size: Option<&CallArg>) {
        if let Some(size) = size
            && let Some(written) = int_literal(&size.value)
            && ![1, 2, 4, 8].contains(&written)
        {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{name}` takes a size of 1, 2, 4 or 8 bytes, found `{written}`"),
                    size.span,
                )
                .with_help("4 is a 32-bit number, 8 a 64-bit one"),
            );
        }
    }

    fn check_base_literal(&mut self, name: &str, base: Option<&CallArg>) {
        if let Some(base) = base
            && let Some(written) = int_literal(&base.value)
            && !(2..=36).contains(&written)
        {
            self.diagnostics.push(
                Diagnostic::error(
                    "typeck",
                    format!("`{name}` needs a base from 2 to 36, found `{written}`"),
                    base.span,
                )
                .with_help("16 is hexadecimal, 8 octal and 2 binary"),
            );
        }
    }

    /// The arguments of a built-in method whose last parameters may be left
    /// out, such as the zone of `moment.hour(zone)`.
    fn expect_optional_arg_types(
        &mut self,
        name: &str,
        args: &[CallArg],
        required: &[Ty],
        optional: &[Ty],
        span: Span,
    ) {
        let max = required.len() + optional.len();
        if args.len() < required.len() || args.len() > max {
            self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!(
                    "`{name}` expects {}, found {}",
                    expected_arguments(required.len(), max),
                    args.len()
                ),
                span,
            ));
        }
        for (a, exp) in args.iter().zip(required.iter().chain(optional)) {
            let act = self.check_expr(&a.value, Some(exp));
            self.unify_value(exp, &act, &a.value, a.span);
        }
    }

    /// A layout written as a literal is checked here rather than when the
    /// program runs.
    fn check_layout_argument(&mut self, layout: Option<&CallArg>, reading: bool) {
        let Some(arg) = layout else {
            return;
        };
        let Expr::String(text, _) = &arg.value else {
            return;
        };
        if let Some(problem) = rsc_diagnostics::layout_problem(text, reading) {
            self.diagnostics.push(
                Diagnostic::error("typeck", problem, arg.span)
                    .with_help(rsc_diagnostics::LAYOUT_HELP),
            );
        }
    }

    fn expect_arg_types(&mut self, name: &str, args: &[CallArg], expected: &[Ty], span: Span) {
        if args.len() != expected.len() {
            self.diagnostics.push(Diagnostic::error(
                "typeck",
                format!(
                    "`{name}` expects {}, found {}",
                    expected_arguments(expected.len(), expected.len()),
                    args.len()
                ),
                span,
            ));
        }
        for (a, exp) in args.iter().zip(expected.iter()) {
            let act = self.check_expr(&a.value, Some(exp));
            self.unify_value(exp, &act, &a.value, a.span);
        }
    }

    // --- Pattern Binding & Exhaustiveness ---

    /// A bare upper-case name in a pattern is read as an enum variant, so
    /// it cannot bind a value. When the value is no enum that is one error
    /// naming the name (and the `const` it would shadow), and the name is
    /// bound anyway so its uses are not reported again.
    fn report_upper_case_binding(
        &mut self,
        pat: &Pattern,
        scrutinee: &Ty,
        in_let: Option<Option<String>>,
    ) -> bool {
        let Pattern::Variant {
            path,
            kind: VariantPatternKind::Unit,
            span,
        } = pat
        else {
            return false;
        };
        let resolved = self.resolve(scrutinee);
        if !self.is_upper_case_binding(pat, &resolved) {
            return false;
        }
        let name = &path[0];
        let shown = rsc_diagnostics::display_name(name);
        let lower = lower_case_name(shown);
        let is_const = self.env.consts.contains_key(name);
        let message = if is_const {
            match in_let {
                Some(_) => format!("`{shown}` is a `const`, so `let {shown}` cannot bind it"),
                None => format!("`{shown}` is a `const`, so a pattern cannot bind it"),
            }
        } else {
            format!(
                "`{shown}` starts with an upper-case letter, so a pattern reads it as an enum variant"
            )
        };
        let help = match in_let {
            Some(value) => format!(
                "pick another name, as in `let {lower} = {}`",
                value.as_deref().unwrap_or("...")
            ),
            None => format!("pick another name, as in `{lower}`"),
        };
        self.diagnostics
            .push(Diagnostic::error("typeck", message, *span).with_help(help));
        self.define_local(name.clone(), resolved, false);
        true
    }

    /// A bare upper-case name where the value is no enum: a mistaken
    /// binding, reported by [`Self::report_upper_case_binding`].
    fn is_upper_case_binding(&self, pat: &Pattern, scrutinee: &Ty) -> bool {
        let Pattern::Variant {
            path,
            kind: VariantPatternKind::Unit,
            ..
        } = pat
        else {
            return false;
        };
        path.len() == 1
            && !matches!(self.resolve(scrutinee), Ty::Enum { .. } | Ty::Error)
            && !self.env.structs.contains_key(&path[0])
            && path[0] != "None"
    }

    fn is_refutable_pattern(&self, pat: &Pattern, scrut_ty: &Ty) -> bool {
        match pat {
            Pattern::Wildcard(_) | Pattern::Ident(_, _) => false,
            Pattern::Tuple(elems, _) => {
                if let Ty::Tuple(ts) = self.resolve(scrut_ty) {
                    elems
                        .iter()
                        .zip(ts.iter())
                        .any(|(p, t)| self.is_refutable_pattern(p, t))
                } else {
                    true
                }
            }
            Pattern::Literal(_) | Pattern::List { .. } => true,
            Pattern::Variant { path, .. } => {
                // Single-variant struct/enum destructuring is irrefutable; multi-variant is refutable
                !(path.len() == 1 && self.env.structs.contains_key(&path[0])
                    || self.is_upper_case_binding(pat, scrut_ty))
            }
        }
    }

    /// A plain struct is read by its fields: a pattern that takes one apart
    /// is one error whose help names the fields. A variant of an enum with
    /// named fields keeps its pattern, it is how the variant is told apart.
    /// `subject` is the value a pattern at the top is matched against.
    fn report_struct_pattern(&mut self, pat: &Pattern, subject: Option<String>) {
        match pat {
            Pattern::Variant {
                path,
                kind: VariantPatternKind::Struct { fields },
                span,
            } if path.len() == 1 && self.env.structs.contains_key(&path[0]) => {
                let value = subject.unwrap_or_else(|| "value".to_string());
                let reads: Vec<String> = fields
                    .iter()
                    .map(|field| format!("`{value}.{}`", field.name))
                    .collect();
                self.diagnostics.push(
                    Diagnostic::error(
                        "typeck",
                        "a struct is read by its fields, not taken apart by a pattern",
                        *span,
                    )
                    .with_help(format!("write {}", reads.join(", "))),
                );
                for field in fields {
                    if let Some(inner) = &field.pattern {
                        self.report_struct_pattern(inner, None);
                    }
                }
            }
            Pattern::Variant { kind, .. } => match kind {
                VariantPatternKind::Unit => {}
                VariantPatternKind::Tuple(parts) => {
                    for part in parts {
                        self.report_struct_pattern(part, None);
                    }
                }
                VariantPatternKind::Struct { fields } => {
                    for field in fields {
                        if let Some(inner) = &field.pattern {
                            self.report_struct_pattern(inner, None);
                        }
                    }
                }
            },
            Pattern::Tuple(parts, _) => {
                for part in parts {
                    self.report_struct_pattern(part, None);
                }
            }
            Pattern::List { elements, .. } => {
                for element in elements {
                    self.report_struct_pattern(element, None);
                }
            }
            Pattern::Wildcard(_) | Pattern::Ident(..) | Pattern::Literal(_) => {}
        }
    }

    /// Binds the names of `pat` to the parts of `scrut_ty`. A name whose part
    /// could not be determined (the value already failed to check, or the
    /// pattern does not fit it) is bound to the error type, so that using it
    /// does not report "unknown identifier" on top of the real mistake.
    fn bind_pattern(&mut self, pat: &Pattern, scrut_ty: &Ty, mutable: bool) {
        self.scopes.push(HashMap::new());
        self.bind_pattern_parts(pat, scrut_ty, mutable);
        let mut bound = self.scopes.pop().unwrap_or_default();

        let mut names = Vec::new();
        collect_pattern_names(pat, &mut names);
        for name in names {
            let binding = bound.remove(&name).unwrap_or(LocalBinding {
                ty: Ty::Error,
                mutable,
                tracked: None,
                constant: None,
                parameter: false,
            });
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(name, binding);
            }
        }
        // An upper-case name that was reported and bound anyway, so that its
        // uses are not reported again.
        if let Some(scope) = self.scopes.last_mut() {
            scope.extend(bound);
        }
    }

    fn bind_pattern_parts(&mut self, pat: &Pattern, scrut_ty: &Ty, mutable: bool) {
        let resolved = self.resolve(scrut_ty);
        match pat {
            Pattern::Wildcard(_) => {}
            Pattern::Ident(name, span) => {
                self.define_tracked(name.clone(), resolved, mutable, *span, TrackedKind::Pattern);
            }
            Pattern::Literal(lit) => {
                let lit_ty = self.check_expr(lit, Some(&resolved));
                self.unify(&resolved, &lit_ty, pat.span());
            }
            Pattern::Tuple(pats, span) => match resolved {
                Ty::Tuple(ts) if ts.len() == pats.len() => {
                    for (p, t) in pats.iter().zip(ts.iter()) {
                        self.bind_pattern_parts(p, t, mutable);
                    }
                }
                Ty::Error => {}
                other => {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "cannot match {}-element tuple pattern against `{}`",
                            pats.len(),
                            other.display()
                        ),
                        *span,
                    ));
                }
            },
            Pattern::List { elements, span, .. } => match resolved {
                Ty::List(elem_ty) => {
                    for p in elements {
                        self.bind_pattern_parts(p, &elem_ty, mutable);
                    }
                }
                Ty::Error => {}
                other => {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!(
                            "cannot match list pattern `[...]` against `{}`",
                            other.display()
                        ),
                        *span,
                    ));
                }
            },
            Pattern::Variant { path, kind, span } => {
                // Built-in `Option` (`Some` / `None`) and `Result` (`Ok` / `Err`)
                if path.len() == 1 {
                    match (path[0].as_str(), &resolved, kind) {
                        ("None", Ty::Option(_), VariantPatternKind::Unit) => return,
                        ("Some", Ty::Option(inner), VariantPatternKind::Tuple(args))
                            if args.len() == 1 =>
                        {
                            self.bind_pattern_parts(&args[0], inner, mutable);
                            return;
                        }
                        ("Ok", Ty::Result(ok, _), VariantPatternKind::Tuple(args))
                            if args.len() == 1 =>
                        {
                            self.bind_pattern_parts(&args[0], ok, mutable);
                            return;
                        }
                        ("Err", Ty::Result(_, err), VariantPatternKind::Tuple(args))
                            if args.len() == 1 =>
                        {
                            self.bind_pattern_parts(&args[0], err, mutable);
                            return;
                        }
                        _ => {}
                    }

                    // Struct destructuring `Degree { id, code, .. }`
                    if let Some(s_info) = self.env.structs.get(&path[0]).cloned() {
                        let t_args = match &resolved {
                            Ty::Struct { name, args } if name == &s_info.name => args.clone(),
                            _ => {
                                self.diagnostics.push(Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "expected `{}`, found `{}`",
                                        s_info.name,
                                        resolved.display()
                                    ),
                                    *span,
                                ));
                                return;
                            }
                        };
                        let mut mapping = HashMap::new();
                        for (tp, arg) in s_info.type_params.iter().zip(t_args.iter()) {
                            mapping.insert(tp.clone(), arg.clone());
                        }
                        if let VariantPatternKind::Struct { fields, .. } = kind {
                            for fp in fields {
                                if let Some(df) = s_info.fields.iter().find(|f| f.name == fp.name) {
                                    let f_ty = self.instantiate(&df.ty, &mapping);
                                    if let Some(sub_pat) = &fp.pattern {
                                        self.bind_pattern_parts(sub_pat, &f_ty, mutable);
                                    } else {
                                        self.define_tracked(
                                            fp.name.clone(),
                                            f_ty,
                                            mutable,
                                            fp.span,
                                            TrackedKind::ShorthandField,
                                        );
                                    }
                                } else {
                                    self.diagnostics.push(Diagnostic::error(
                                        "typeck",
                                        format!(
                                            "struct `{}` has no field `{}`",
                                            s_info.name, fp.name
                                        ),
                                        fp.span,
                                    ));
                                }
                            }
                        }
                        return;
                    }
                }

                // User Enum Variant `Enum::Variant` or unqualified `Variant` when scrutinee is `Enum`
                let (enum_name, var_name) = if path.len() == 2 {
                    (path[0].clone(), path[1].clone())
                } else if let Ty::Enum { name, .. } = &resolved {
                    (name.clone(), path[0].clone())
                } else {
                    if resolved != Ty::Error
                        && !self.report_upper_case_binding(pat, &resolved, None)
                    {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!(
                                "cannot match pattern `{}` against `{}`",
                                path.join("::"),
                                resolved.display()
                            ),
                            *span,
                        ));
                    }
                    return;
                };

                let Some(e_info) = self.env.enums.get(&enum_name).cloned() else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!("unknown enum `{enum_name}` in pattern"),
                        *span,
                    ));
                    return;
                };

                let t_args = match &resolved {
                    Ty::Enum { name, args } if name == &enum_name => args.clone(),
                    Ty::Var(_) => {
                        let args: Vec<_> = e_info
                            .type_params
                            .iter()
                            .map(|_| self.fresh_var())
                            .collect();
                        let enum_ty = Ty::Enum {
                            name: enum_name.clone(),
                            args: args.clone(),
                        };
                        self.unify(&resolved, &enum_ty, *span);
                        args
                    }
                    Ty::Error => return,
                    other => {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!("expected `{enum_name}`, found `{}`", other.display()),
                            *span,
                        ));
                        return;
                    }
                };

                let mut mapping = HashMap::new();
                for (tp, arg) in e_info.type_params.iter().zip(t_args.iter()) {
                    mapping.insert(tp.clone(), arg.clone());
                }

                let Some(v_info) = e_info.variants.get(&var_name) else {
                    self.diagnostics.push(Diagnostic::error(
                        "typeck",
                        format!("enum `{enum_name}` has no variant `{var_name}`"),
                        *span,
                    ));
                    return;
                };

                if path.len() == 1 {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "typeck",
                            "a variant in a pattern is written with its enum",
                            *span,
                        )
                        .with_help(format!("write `{enum_name}::{var_name}`")),
                    );
                }

                match (v_info, kind) {
                    (VariantInfo::Unit, VariantPatternKind::Unit) => {}
                    (VariantInfo::Tuple(tys), VariantPatternKind::Tuple(pats)) => {
                        if pats.len() != tys.len() {
                            let mut parts: Vec<String> = pats
                                .iter()
                                .take(tys.len())
                                .map(|part| match part {
                                    Pattern::Ident(name, _) => name.clone(),
                                    Pattern::Wildcard(_) => "_".to_string(),
                                    _ => "...".to_string(),
                                })
                                .collect();
                            parts.resize(tys.len(), "_".to_string());
                            self.diagnostics.push(
                                Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "`{enum_name}::{var_name}` has {} part{}, the pattern names {}",
                                        tys.len(),
                                        if tys.len() == 1 { "" } else { "s" },
                                        pats.len()
                                    ),
                                    *span,
                                )
                                .with_help(format!(
                                    "name every part, with `_` for one that is not used: `{enum_name}::{var_name}({})`",
                                    parts.join(", ")
                                )),
                            );
                        }
                        for (index, p) in pats.iter().enumerate() {
                            let part_ty = tys
                                .get(index)
                                .map_or(Ty::Error, |t| self.instantiate(t, &mapping));
                            self.bind_pattern_parts(p, &part_ty, mutable);
                        }
                    }
                    (VariantInfo::Struct(v_fields), VariantPatternKind::Struct { fields, .. }) => {
                        for fp in fields {
                            if let Some(df) = v_fields.iter().find(|f| f.name == fp.name) {
                                let f_ty = self.instantiate(&df.ty, &mapping);
                                if let Some(sub_pat) = &fp.pattern {
                                    self.bind_pattern_parts(sub_pat, &f_ty, mutable);
                                } else {
                                    self.define_tracked(
                                        fp.name.clone(),
                                        f_ty,
                                        mutable,
                                        fp.span,
                                        TrackedKind::ShorthandField,
                                    );
                                }
                            } else {
                                self.diagnostics.push(Diagnostic::error(
                                    "typeck",
                                    format!(
                                        "variant `{enum_name}::{var_name}` has no field `{}`",
                                        fp.name
                                    ),
                                    fp.span,
                                ));
                            }
                        }
                    }
                    _ => {
                        self.diagnostics.push(Diagnostic::error(
                            "typeck",
                            format!("mismatched pattern shape for `{enum_name}::{var_name}`"),
                            *span,
                        ));
                    }
                }
            }
        }
    }

    fn check_exhaustiveness(&mut self, scrut_ty: &Ty, arms: &[MatchArm], span: Span) {
        let resolved = self.resolve(scrut_ty);
        if resolved == Ty::Error {
            return;
        }

        // Any unguarded wildcard `_` or variable binding `x` covers all remaining cases
        let has_catch_all = arms
            .iter()
            .any(|arm| arm.guard.is_none() && self.pattern_is_catch_all(&arm.pattern));
        if has_catch_all {
            return;
        }

        match resolved {
            Ty::Bool => {
                let mut saw_true = false;
                let mut saw_false = false;
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    if let Pattern::Literal(e) = &arm.pattern {
                        match e.as_ref() {
                            Expr::Bool(true, _) => saw_true = true,
                            Expr::Bool(false, _) => saw_false = true,
                            _ => {}
                        }
                    }
                }
                let mut missing = Vec::new();
                if !saw_true {
                    missing.push("true");
                }
                if !saw_false {
                    missing.push("false");
                }
                if !missing.is_empty() {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "exhaustiveness",
                            format!(
                                "non-exhaustive `match` on `Bool`: missing `{}`",
                                missing.join("`, `")
                            ),
                            span,
                        )
                        .with_help(format!("add match arm `{} => ...`", missing[0])),
                    );
                }
            }
            Ty::Option(_) => {
                let mut saw_some = false;
                let mut saw_none = false;
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    if let Pattern::Variant { path, .. } = &arm.pattern
                        && let Some(last) = path.last()
                    {
                        if last == "Some" {
                            saw_some = true;
                        } else if last == "None" {
                            saw_none = true;
                        }
                    }
                }
                let mut missing = Vec::new();
                if !saw_some {
                    missing.push("Some(_)");
                }
                if !saw_none {
                    missing.push("None");
                }
                if !missing.is_empty() {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "exhaustiveness",
                            format!(
                                "non-exhaustive `match` on optional value: missing `{}`",
                                missing.join("`, `")
                            ),
                            span,
                        )
                        .with_help(format!("add match arm `{} => ...`", missing[0])),
                    );
                }
            }
            Ty::Result(_, _) => {
                let mut saw_ok = false;
                let mut saw_err = false;
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    if let Pattern::Variant { path, .. } = &arm.pattern
                        && let Some(last) = path.last()
                    {
                        if last == "Ok" {
                            saw_ok = true;
                        } else if last == "Err" {
                            saw_err = true;
                        }
                    }
                }
                let mut missing = Vec::new();
                if !saw_ok {
                    missing.push("Ok(_)");
                }
                if !saw_err {
                    missing.push("Err(_)");
                }
                if !missing.is_empty() {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "exhaustiveness",
                            format!(
                                "non-exhaustive `match` on `Result`: missing `{}`",
                                missing.join("`, `")
                            ),
                            span,
                        )
                        .with_help(format!("add match arm `{} => ...`", missing[0])),
                    );
                }
            }
            Ty::Enum { name, .. } => {
                let Some(e_info) = self.env.enums.get(&name) else {
                    return;
                };
                let mut covered = BTreeSet::new();
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    if let Pattern::Variant { path, kind, .. } = &arm.pattern
                        && let Some(v_name) = path.last()
                        && self.variant_subpatterns_irrefutable(kind)
                    {
                        covered.insert(v_name.clone());
                    }
                }
                let missing: Vec<String> = e_info
                    .variant_order
                    .iter()
                    .filter(|v| !covered.contains(*v))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    let first = &missing[0];
                    let sample = match e_info.variants.get(first) {
                        Some(VariantInfo::Unit) => format!("{name}::{first}"),
                        Some(VariantInfo::Tuple(_)) => format!("{name}::{first}(..)"),
                        Some(VariantInfo::Struct(_)) => format!("{name}::{first} {{ .. }}"),
                        None => format!("{name}::{first}"),
                    };
                    self.diagnostics.push(
                        Diagnostic::error(
                            "exhaustiveness",
                            format!(
                                "non-exhaustive `match` on `{name}`: missing variant(s) `{}`",
                                missing.join("`, `")
                            ),
                            span,
                        )
                        .with_help(format!("add match arm `{sample} => ...`")),
                    );
                }
            }
            other => {
                self.diagnostics.push(
                    Diagnostic::error(
                        "exhaustiveness",
                        format!(
                            "non-exhaustive `match` on `{}` requires a catch-all `_ => ...` arm",
                            other.display()
                        ),
                        span,
                    )
                    .with_help("add a final `_ => ...` arm to handle remaining values"),
                );
            }
        }
    }

    /// An arm that earlier arms without a guard already cover can never match:
    /// one error on it.
    fn report_unreachable_arms(&mut self, arms: &[MatchArm]) {
        for (index, arm) in arms.iter().enumerate() {
            let covered = arms[..index].iter().any(|earlier| {
                earlier.guard.is_none() && pattern_covers(&earlier.pattern, &arm.pattern)
            });
            if covered {
                self.diagnostics.push(
                    Diagnostic::error(
                        "exhaustiveness",
                        "this arm can never match",
                        arm.pattern.span(),
                    )
                    .with_help("remove it or move it above the arm that covers it"),
                );
            }
        }
    }

    /// A statement that only computes a value nobody reads.
    fn report_unused_value(&mut self, expr: &Expr, ty: &Ty) {
        let resolved = self.resolve(ty);
        if matches!(
            resolved,
            Ty::Unit | Ty::Never | Ty::Error | Ty::Result(_, _)
        ) {
            return;
        }
        let without_effect = match expr {
            Expr::Int(..)
            | Expr::Float(..)
            | Expr::Decimal(..)
            | Expr::Bool(..)
            | Expr::String(..)
            | Expr::Interpolated(..)
            | Expr::SelfVal(_)
            | Expr::Ident(..)
            | Expr::Path(..)
            | Expr::Tuple(..)
            | Expr::List(..)
            | Expr::Map(..)
            | Expr::StructLit { .. }
            | Expr::Unary { .. }
            | Expr::Binary { .. }
            | Expr::Field { .. }
            | Expr::Index { .. } => true,
            Expr::Call { callee, .. } => {
                matches!(callee.as_ref(), Expr::Ident(name, _) if self.pure_functions.contains(name))
            }
            _ => false,
        };
        if without_effect {
            self.warnings.push(
                Diagnostic::warning("the value of this expression is not used", expr.span())
                    .with_help("bind it with `let` or remove it"),
            );
        }
    }

    fn pattern_is_catch_all(&self, pat: &Pattern) -> bool {
        match pat {
            Pattern::Wildcard(_) | Pattern::Ident(_, _) => true,
            Pattern::Tuple(elems, _) => elems.iter().all(|p| self.pattern_is_catch_all(p)),
            _ => false,
        }
    }

    fn variant_subpatterns_irrefutable(&self, kind: &VariantPatternKind) -> bool {
        match kind {
            VariantPatternKind::Unit => true,
            VariantPatternKind::Tuple(pats) => pats.iter().all(|p| self.pattern_is_catch_all(p)),
            VariantPatternKind::Struct { fields, .. } => fields.iter().all(|f| {
                f.pattern
                    .as_ref()
                    .map(|p| self.pattern_is_catch_all(p))
                    .unwrap_or(true)
            }),
        }
    }
}

/// `text` with the name `name` replaced by `with` wherever it stands alone.
fn replace_name(text: &str, name: &str, with: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word == name {
            out.push_str(with);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in text.chars() {
        if is_word(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// A call as the program would write it, for a help.
fn call_text(expr: &Expr) -> Option<String> {
    let Expr::Call { callee, args, .. } = expr else {
        return expr_text(expr);
    };
    let arguments: Option<Vec<String>> = args
        .iter()
        .map(|arg| {
            if arg.label.is_some() {
                None
            } else {
                condition_text(&arg.value)
            }
        })
        .collect();
    Some(format!(
        "{}({})",
        callee_text(callee),
        arguments?.join(", ")
    ))
}

/// The functions of `module` whose call has no effect: no capability, no
/// printing or asserting, only calls of such functions, no method calls.
fn pure_functions(module: &Module) -> HashSet<String> {
    let mut functions: HashMap<&str, &FnDecl> = HashMap::new();
    for item in &module.items {
        if let Item::Fn(decl) = item
            && decl.sig.capabilities.is_empty()
        {
            functions.insert(decl.sig.name.as_str(), decl);
        }
    }
    let mut pure: HashSet<&str> = functions.keys().copied().collect();
    loop {
        let impure: Vec<&str> = pure
            .iter()
            .copied()
            .filter(|name| {
                let mut impure = false;
                rsc_parser::visit::for_each_expr_in_block(&functions[name].body, &mut |part| {
                    match part {
                        Expr::MethodCall { .. } | Expr::Mock { .. } | Expr::Closure { .. } => {
                            impure = true;
                        }
                        Expr::Call { callee, .. } => match callee.as_ref() {
                            Expr::Ident(called, _) => {
                                if !matches!(called.as_str(), "Some" | "Ok" | "Err")
                                    && !pure.contains(called.as_str())
                                {
                                    impure = true;
                                }
                            }
                            _ => impure = true,
                        },
                        _ => {}
                    }
                });
                impure
            })
            .collect();
        if impure.is_empty() {
            break;
        }
        for name in impure {
            pure.remove(name);
        }
    }
    pure.into_iter().map(str::to_string).collect()
}

/// Whether every value the pattern `later` matches is also matched by `earlier`.
fn pattern_covers(earlier: &Pattern, later: &Pattern) -> bool {
    match (earlier, later) {
        (Pattern::Wildcard(_) | Pattern::Ident(..), _) => true,
        (Pattern::Literal(a), Pattern::Literal(b)) => match (a.as_ref(), b.as_ref()) {
            (Expr::Int(x, _), Expr::Int(y, _)) => x == y,
            (Expr::Bool(x, _), Expr::Bool(y, _)) => x == y,
            (Expr::String(x, _), Expr::String(y, _)) => x == y,
            _ => false,
        },
        (Pattern::Tuple(a, _), Pattern::Tuple(b, _)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| pattern_covers(x, y))
        }
        (
            Pattern::List {
                elements: a,
                has_rest: a_rest,
                ..
            },
            Pattern::List {
                elements: b,
                has_rest: b_rest,
                ..
            },
        ) => {
            let long_enough = if *a_rest {
                b.len() >= a.len()
            } else {
                !*b_rest && b.len() == a.len()
            };
            long_enough && a.iter().zip(b).all(|(x, y)| pattern_covers(x, y))
        }
        (
            Pattern::Variant {
                path: a_path,
                kind: a_kind,
                ..
            },
            Pattern::Variant {
                path: b_path,
                kind: b_kind,
                ..
            },
        ) => {
            a_path.last() == b_path.last()
                && match (a_kind, b_kind) {
                    (VariantPatternKind::Unit, VariantPatternKind::Unit) => true,
                    (VariantPatternKind::Tuple(a), VariantPatternKind::Tuple(b)) => {
                        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| pattern_covers(x, y))
                    }
                    (
                        VariantPatternKind::Struct { fields: a },
                        VariantPatternKind::Struct { fields: b },
                    ) => a.iter().all(|field| match &field.pattern {
                        None => true,
                        Some(pattern) => b
                            .iter()
                            .find(|other| other.name == field.name)
                            .is_some_and(|other| match &other.pattern {
                                Some(inner) => pattern_covers(pattern, inner),
                                None => {
                                    matches!(pattern, Pattern::Wildcard(_) | Pattern::Ident(..))
                                }
                            }),
                    }),
                    _ => false,
                }
        }
        _ => false,
    }
}

/// `items[i]`, `m[k]`, and fields and indexes of them that have an index on
/// the way, with no optional chain: a place that holds an element.
fn is_element_place(expr: &Expr) -> bool {
    fn walk(expr: &Expr, found_index: bool) -> bool {
        match expr {
            Expr::Index { base, .. } => walk(base, true),
            Expr::Field {
                base,
                optional: false,
                ..
            } => walk(base, found_index),
            Expr::Ident(_, _) | Expr::SelfVal(_) => found_index,
            _ => false,
        }
    }
    walk(expr, false)
}

/// Whether a `?.` is on the way of an assignment target.
fn has_optional_chain(expr: &Expr) -> bool {
    match expr {
        Expr::Field { base, optional, .. } => *optional || has_optional_chain(base),
        Expr::Index { base, .. } => has_optional_chain(base),
        _ => false,
    }
}

/// Calls `visit` with the name of every type parameter inside `ty`.
fn walk_params(ty: &Ty, visit: &mut dyn FnMut(&str)) {
    match ty {
        Ty::Param(name) => visit(name),
        Ty::List(inner) | Ty::Option(inner) => walk_params(inner, visit),
        Ty::Map(a, b) | Ty::Result(a, b) => {
            walk_params(a, visit);
            walk_params(b, visit);
        }
        Ty::Tuple(parts) => parts.iter().for_each(|part| walk_params(part, visit)),
        Ty::Struct { args, .. } | Ty::Enum { args, .. } | Ty::Interface { args, .. } => {
            args.iter().for_each(|arg| walk_params(arg, visit));
        }
        Ty::Fn { params, ret, .. } => {
            params.iter().for_each(|param| walk_params(param, visit));
            walk_params(ret, visit);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsc_parser::parse_source;

    fn typecheck(src: &str) -> (TypeEnv, Vec<Diagnostic>) {
        let (module, mut diags) = parse_source(0, src);
        assert!(diags.is_empty(), "parse errors: {diags:#?}");
        let (env, tc_diags) = check_module(&module);
        diags.extend(tc_diags);
        (env, diags)
    }

    fn messages(src: &str) -> Vec<String> {
        let (_, diags) = typecheck(src);
        diags.into_iter().map(|d| d.message).collect()
    }

    /// The tables promise a method in every "no method" help, so each entry
    /// must be one the checker resolves (it may still object to the missing
    /// arguments of this probe call).
    #[test]
    fn every_listed_method_of_a_built_in_type_resolves() {
        let receivers: [(&str, &[&str]); 13] = [
            ("Int", INT_METHODS),
            ("Float", FLOAT_METHODS),
            ("Decimal", DECIMAL_METHODS),
            ("BigInt", BIG_INT_METHODS),
            ("Bool", BOOL_METHODS),
            ("String", STRING_METHODS),
            ("Bytes", BYTES_METHODS),
            ("DateTime", DATE_TIME_METHODS),
            ("Html", HTML_METHODS),
            ("List<Int>", LIST_METHODS),
            ("Map<String, Int>", MAP_METHODS),
            ("Int?", OPTION_METHODS),
            ("Result<Int, String>", RESULT_METHODS),
        ];

        let unresolved: Vec<String> = receivers
            .iter()
            .flat_map(|(ty, methods)| methods.iter().map(move |method| (ty, method)))
            .flat_map(|(ty, method)| {
                messages(&format!(
                    "fn probe(value: {ty}) {{ var copy = value\n let _ = copy.{method}() }}"
                ))
            })
            .filter(|message| message.contains("has no method"))
            .collect();

        assert_eq!(unresolved, Vec::<String>::new());
    }

    #[test]
    fn every_listed_static_method_of_a_built_in_type_resolves() {
        let unresolved: Vec<String> = BUILTIN_STATIC_METHODS
            .iter()
            .flat_map(|(ty, methods)| methods.iter().map(move |method| (ty, method)))
            .flat_map(|(ty, method)| messages(&format!("fn probe() {{ let _ = {ty}.{method}() }}")))
            .filter(|message| message.contains("has no static method"))
            .collect();

        assert_eq!(unresolved, Vec::<String>::new());
    }

    #[test]
    fn method_tables_are_sorted_so_that_helps_list_them_in_order() {
        let tables = [
            INT_METHODS,
            FLOAT_METHODS,
            DECIMAL_METHODS,
            BIG_INT_METHODS,
            BOOL_METHODS,
            STRING_METHODS,
            BYTES_METHODS,
            DATE_TIME_METHODS,
            HTML_METHODS,
            LIST_METHODS,
            MAP_METHODS,
            OPTION_METHODS,
            RESULT_METHODS,
        ];

        assert!(tables.iter().all(|table| table.is_sorted()));
    }

    #[test]
    fn help_for_a_type_with_many_methods_says_how_many_are_not_listed() {
        let available: Vec<String> = (10..30).map(|n| format!("method_{n}")).collect();

        let help = available_methods_help("Big", "frobnicate", &available);

        assert!(help.ends_with("`method_25`, and 4 more"), "{help}");
    }

    #[test]
    fn typechecks_structs_enums_for_comprehensions_and_capabilities() {
        let src = r#"
pub capability Sql {
    fn query<T>(sql: String, params: List<Int> = []) -> Result<List<T>, String>
}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
}

impl Degree {
    pub fn badge(self) -> String {
        "${self.code} (${self.years}y)"
    }

    pub fn extend(mut self, extra: Int) {
        self.years += extra
    }
}

pub fn load_badges() -> Result<List<String>, String> !Sql {
    let rows = Sql.query<Degree>("SELECT id, code, years FROM degree")?
    let badges = for d in rows {
        if d.years < 3 { continue }
        var copy = Degree { ...d, years: d.years }
        copy.extend(1)
        copy.badge()
    }
    Ok(badges)
}

test "mocked Sql discharges !Sql capability cleanly" {
    let res = mock Sql {
        query(_sql, _params) => Ok([Degree { id: 1, code: "BSC" }])
    } in {
        load_badges()
    }
    assert_eq(res, Ok(["BSC (4y)"]))
}
"#;
        let (env, diags) = typecheck(src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:#?}");
        assert_eq!(env.list_for_spans.len(), 1);
    }

    #[test]
    fn catches_missing_capability_immutable_mutation_and_non_exhaustive_match() {
        let src = r#"
pub capability Sql {
    fn exec(sql: String) -> Result<Int, String>
}

pub enum Status {
    Pending,
    Paid { id: String },
    Refunded,
}

pub fn broken(s: Status) -> Result<Int, String> {
    let count = 0
    count = 1

    let label = match s {
        Status::Pending => "wait",
        Status::Paid { id } => id,
    }

    Sql.exec(label)
}
"#;
        let (_, diags) = typecheck(src);
        assert_eq!(diags.len(), 3, "expected 3 diagnostics, got: {diags:#?}");
        assert!(
            diags[0]
                .message
                .contains("cannot mutate immutable binding `count`")
        );
        assert!(diags[1].message.contains("missing variant(s) `Refunded`"));
        assert!(
            diags[2]
                .message
                .contains("requires `!Sql` in its signature")
        );
    }
}
