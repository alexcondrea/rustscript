//! Register Bytecode Compiler & Copy-on-Write Virtual Machine (`rsc-vm`).
//!
//! Compiles `rsc-ir` functions into compact register-based bytecode (`Reg = u16`)
//! and executes them with `Arc::make_mut` Copy-on-Write value semantics, XSS-safe
//! `<Html>` rendering, zero-boilerplate JSON codecs, and deterministic `mock` dispatch.

mod big_int;
mod binary;
mod bytes;
mod encoding;
mod fuzz;
mod lazy;
mod math;
mod text;
pub mod time;

pub use fuzz::{FuzzReport, FuzzSettings};
pub use lazy::{LazyField, LazySource};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub use num_bigint::BigInt;
use num_traits::Zero;

/// A `BigInt` in decimal digits, read the way `BigInt.parse(text)` reads it.
pub fn parse_big_int(text: &str) -> Option<BigInt> {
    big_int::parse(text, 10)
}
use text::{is_text_method, text_method};
use time::{duration_unit, is_time_method, parse_date, parse_date_time, time_method};

use rsc_diagnostics::{
    JSON_PATCH_ABSENT, JSON_PATCH_SET, display_name, is_json_patch, strip_module_prefixes,
};
use rsc_ir::{
    Decimal, FuncId, IrBinOp, IrEnumDef, IrEnumPatternPayload, IrEnumPayload, IrExpr, IrFunction,
    IrHtmlChild, IrLValue, IrMatchArm, IrPattern, IrProgram, IrStmt, IrStructDef, IrUnaryOp, Ty,
    collect_free_vars, collect_written_vars, is_plain_number,
};

pub type Reg = u16;

/// The entries of a `Map`, in insertion order and found by a hash of the key.
pub type MapEntries = indexmap::IndexMap<Value, Value>;

/// `data` in padded base64, as `data.to_base64()` writes it.
pub fn encode_base64(data: &[u8]) -> String {
    encoding::encode("to_base64", data, true)
}

/// The bytes of a base64 text, padded or not, as `Bytes.from_base64` reads
/// them.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    encoding::decode("from_base64", text)
}

/// A `Map` of pairs read from outside (headers, a query, a JSON object):
/// a key that comes again keeps its first value, which is the one a lookup
/// found when the pairs were kept as they came.
pub fn map_keeping_first(pairs: impl IntoIterator<Item = (Value, Value)>) -> MapEntries {
    let mut entries = MapEntries::new();
    for (key, value) in pairs {
        entries.entry(key).or_insert(value);
    }
    entries
}

// ============================================================================
// 1. Copy-on-Write Runtime Values (`Arc::make_mut` Value Semantics)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct StructVal {
    pub name: String,
    pub fields: Vec<(String, Value)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EnumData {
    Unit,
    Tuple(Vec<Value>),
    Struct(Vec<(String, Value)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumVal {
    pub enum_name: String,
    pub variant: String,
    pub data: EnumData,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HtmlNode {
    EscapedText(String),
    /// Markup written as it is: what `template::render_html` wrote, every
    /// value in it already escaped for where it stands.
    Raw(String),
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
        children: Vec<HtmlNode>,
    },
    Fragment(Vec<HtmlNode>),
}

impl HtmlNode {
    pub fn render(&self) -> String {
        let mut out = String::new();
        self.write_into(&mut out);
        out
    }

    fn write_into(&self, out: &mut String) {
        match self {
            HtmlNode::EscapedText(s) => out.push_str(&escape_html(s)),
            HtmlNode::Raw(markup) => out.push_str(markup),
            HtmlNode::Fragment(nodes) => {
                for n in nodes {
                    n.write_into(out);
                }
            }
            HtmlNode::Element {
                tag,
                attrs,
                children,
            } => {
                out.push('<');
                out.push_str(tag);
                for (k, v) in attrs {
                    out.push(' ');
                    out.push_str(k);
                    if !v.is_empty() || k != "disabled" {
                        out.push_str("=\"");
                        out.push_str(&escape_html(v));
                        out.push('"');
                    }
                }
                if is_void_tag(tag) && children.is_empty() {
                    out.push_str(" />");
                    return;
                }
                out.push('>');
                for c in children {
                    c.write_into(out);
                }
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
        }
    }
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "source"
    )
}

/// A URL that a program puts into an attribute stays as it is when it is
/// relative or has the scheme `http`, `https`, `mailto` or `tel`; any other
/// scheme (`javascript:`, `data:`, ...) becomes `#`. The scheme is read as a
/// browser reads it: control characters and spaces around and inside are
/// dropped and the case does not matter. Of a `srcset` the first URL decides.
pub fn safe_url(raw: String) -> String {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let first = cleaned
        .split(|c: char| c.is_whitespace() || c == ',')
        .find(|part| !part.is_empty())
        .unwrap_or("");
    let before_path = first.find(['/', '?', '#']).unwrap_or(first.len());
    let Some(colon) = first[..before_path].find(':') else {
        return raw;
    };
    let scheme = &first[..colon];
    let is_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !is_scheme
        || matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "https" | "mailto" | "tel"
        )
    {
        return raw;
    }
    "#".to_string()
}

pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClosureVal {
    pub func_id: FuncId,
    pub captures: Vec<Value>,
}

#[derive(Debug, Clone)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    /// A whole number of any size.
    BigInt(Arc<BigInt>),
    String(Arc<String>),
    Bytes(Arc<Vec<u8>>),
    /// Nanoseconds since 1970-01-01T00:00:00Z
    DateTime(i128),
    /// Nanoseconds
    Duration(i64),
    /// Days since 1970-01-01
    Date(i64),
    Zone(Arc<time::ZoneVal>),
    Html(Arc<HtmlNode>),
    Tuple(Arc<Vec<Value>>),
    List(Arc<Vec<Value>>),
    /// Insertion-ordered deterministic Map
    Map(Arc<MapEntries>),
    Option(Option<Box<Value>>),
    Result {
        is_ok: bool,
        val: Box<Value>,
    },
    Struct(Arc<StructVal>),
    Enum(Arc<EnumVal>),
    Closure(Arc<ClosureVal>),
    /// A `String` or `Bytes` field a host fills in on the first look (the
    /// body of a request to a server); settled before a program sees it.
    Lazy(Arc<LazyField>),
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Lazy(a), b) => a.settle_or_empty() == *b,
            (a, Value::Lazy(b)) => *a == b.settle_or_empty(),
            (Value::Unit, Value::Unit) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Decimal(a), Value::Decimal(b)) => a == b,
            (Value::BigInt(a), Value::BigInt(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Bytes(a), Value::Bytes(b)) => a == b,
            (Value::DateTime(a), Value::DateTime(b)) => a == b,
            (Value::Duration(a), Value::Duration(b)) => a == b,
            (Value::Date(a), Value::Date(b)) => a == b,
            (Value::Zone(a), Value::Zone(b)) => a == b,
            (Value::Html(a), Value::Html(b)) => a == b,
            (Value::Tuple(a), Value::Tuple(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Map(a), Value::Map(b)) => {
                Arc::ptr_eq(a, b)
                    || (a.len() == b.len()
                        && a.iter().all(|(key, value)| b.get(key) == Some(value)))
            }
            (Value::Option(a), Value::Option(b)) => a == b,
            (
                Value::Result {
                    is_ok: a_ok,
                    val: a,
                },
                Value::Result {
                    is_ok: b_ok,
                    val: b,
                },
            ) => a_ok == b_ok && a == b,
            (Value::Struct(a), Value::Struct(b)) => a == b,
            (Value::Enum(a), Value::Enum(b)) => a == b,
            (Value::Closure(a), Value::Closure(b)) => a == b,
            _ => false,
        }
    }
}

/// Equal values have the same hash, as a `Map` key needs: `0.0` and `-0.0`
/// alike, a `Decimal` by its value whatever its scale, a `Map` whatever the
/// order of its entries. Values that are never keys hash by their kind.
impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        if let Value::Lazy(field) = self {
            return field.settle_or_empty().hash(state);
        }
        std::mem::discriminant(self).hash(state);
        match self {
            Value::Bool(b) => b.hash(state),
            Value::Int(n) => n.hash(state),
            Value::Float(v) => {
                let v = if *v == 0.0 { 0.0 } else { *v };
                v.to_bits().hash(state);
            }
            Value::Decimal(d) => d.normalized_parts().hash(state),
            Value::BigInt(n) => n.hash(state),
            Value::String(s) => s.hash(state),
            Value::Bytes(b) => b.hash(state),
            Value::DateTime(ts) => ts.hash(state),
            Value::Duration(d) | Value::Date(d) => d.hash(state),
            Value::Tuple(items) | Value::List(items) => items.hash(state),
            Value::Map(entries) => {
                entries.len().hash(state);
                let mut sum = 0u64;
                for entry in entries.iter() {
                    let mut entry_state = std::hash::DefaultHasher::new();
                    entry.hash(&mut entry_state);
                    sum = sum.wrapping_add(entry_state.finish());
                }
                sum.hash(state);
            }
            Value::Option(inner) => inner.hash(state),
            Value::Result { is_ok, val } => {
                is_ok.hash(state);
                val.hash(state);
            }
            Value::Struct(s) => {
                s.name.hash(state);
                for (name, value) in &s.fields {
                    name.hash(state);
                    value.hash(state);
                }
            }
            Value::Enum(e) => {
                e.enum_name.hash(state);
                e.variant.hash(state);
                match &e.data {
                    EnumData::Unit => {}
                    EnumData::Tuple(values) => values.hash(state),
                    EnumData::Struct(fields) => {
                        for (name, value) in fields {
                            name.hash(state);
                            value.hash(state);
                        }
                    }
                }
            }
            Value::Unit | Value::Zone(_) | Value::Html(_) | Value::Closure(_) | Value::Lazy(_) => {}
        }
    }
}

/// `Name { field: value, ... }`, every field as `debug_str` shows it.
fn struct_text(s: &StructVal) -> String {
    let fields: Vec<_> = s
        .fields
        .iter()
        .map(|(k, v)| format!("{k}: {}", v.debug_str()))
        .collect();
    format!("{} {{ {} }}", display_name(&s.name), fields.join(", "))
}

/// The messages of a standard `Error` and of each of its causes, joined by
/// `": "` from the outside in (`load config: file missing`); `None` for any
/// other value. The standard `Error` is told by its fields, since a program
/// without a standard import may name a type of its own `Error`.
pub fn error_chain_text(value: &Value) -> Option<String> {
    let mut messages = Vec::new();
    let mut link = value;
    loop {
        let Value::Struct(error) = link else {
            return None;
        };
        let [
            (message_name, Value::String(message)),
            (kind_name, Value::Enum(kind)),
            (cause_name, cause),
        ] = error.fields.as_slice()
        else {
            return None;
        };
        if display_name(&error.name) != "Error"
            || message_name != "message"
            || kind_name != "kind"
            || display_name(&kind.enum_name) != "ErrorKind"
            || cause_name != "cause"
        {
            return None;
        }
        messages.push(message.as_str());
        match cause {
            Value::Option(Some(cause)) => link = cause,
            Value::Option(None) => return Some(messages.join(": ")),
            _ => return None,
        }
    }
}

/// A NaN `Float` key is never found again, as it is not equal to itself.
impl Eq for Value {}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Unit => write!(f, "()"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(n) => write!(f, "{n}"),
            Value::Float(v) => write!(f, "{v}"),
            Value::Decimal(d) => write!(f, "{d}"),
            Value::BigInt(n) => write!(f, "{n}"),
            Value::String(s) => write!(f, "{s}"),
            Value::Bytes(b) => write!(f, "<Bytes len={}>", b.len()),
            Value::DateTime(ts) => write!(f, "{}", time::format_iso(*ts)),
            Value::Duration(d) => write!(f, "{}", time::format_duration(*d)),
            Value::Date(days) => write!(f, "{}", time::format_date(*days)),
            Value::Zone(zone) => write!(f, "{}", zone.name),
            Value::Html(h) => write!(f, "{}", h.render()),
            Value::Tuple(ts) => {
                let parts: Vec<_> = ts.iter().map(|v| v.debug_str()).collect();
                write!(f, "({})", parts.join(", "))
            }
            Value::List(items) => {
                let parts: Vec<_> = items.iter().map(|v| v.debug_str()).collect();
                write!(f, "[{}]", parts.join(", "))
            }
            Value::Map(entries) => {
                let parts: Vec<_> = entries
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.debug_str(), v.debug_str()))
                    .collect();
                write!(f, "{{{}}}", parts.join(", "))
            }
            Value::Option(Some(v)) => write!(f, "Some({})", v.debug_str()),
            Value::Option(None) => write!(f, "None"),
            Value::Result { is_ok: true, val } => write!(f, "Ok({})", val.debug_str()),
            Value::Result { is_ok: false, val } => write!(f, "Err({})", val.debug_str()),
            Value::Struct(s) => match error_chain_text(self) {
                Some(chain) => write!(f, "{chain}"),
                None => write!(f, "{}", struct_text(s)),
            },
            Value::Enum(e) => {
                let enum_name = display_name(&e.enum_name);
                match &e.data {
                    EnumData::Unit => write!(f, "{enum_name}::{}", e.variant),
                    EnumData::Tuple(vs) => {
                        let ps: Vec<_> = vs.iter().map(|v| v.debug_str()).collect();
                        write!(f, "{enum_name}::{}({})", e.variant, ps.join(", "))
                    }
                    EnumData::Struct(fs) => {
                        let ps: Vec<_> = fs
                            .iter()
                            .map(|(k, v)| format!("{k}: {}", v.debug_str()))
                            .collect();
                        write!(f, "{enum_name}::{} {{ {} }}", e.variant, ps.join(", "))
                    }
                }
            }
            Value::Closure(c) => write!(f, "<fn#{}>", c.func_id),
            Value::Lazy(field) => write!(f, "{}", field.settle_or_empty()),
        }
    }
}

impl Value {
    /// The value as a list or a failed `assert_eq` shows it: a text in
    /// quotes, and a standard `Error` with every field, its kind included.
    pub fn debug_str(&self) -> String {
        match self {
            Value::String(s) => quoted(s),
            Value::Struct(s) => struct_text(s),
            Value::Lazy(field) => field.settle_or_empty().debug_str(),
            other => other.to_string(),
        }
    }

    /// Zero-boilerplate JSON encoder with flat `{ "type": "Variant", ... }`
    /// discriminated unions. A `Float` that is not a number has no JSON
    /// form: the error says which one it met.
    /// An enum whose variants carry no data, as `enums` declares it, is
    /// written as the name of its variant (`"Active"`).
    pub fn to_json(&self, enums: &HashMap<String, IrEnumDef>) -> Result<String, String> {
        let mut out = String::new();
        self.write_json(&mut out, enums)?;
        Ok(out)
    }

    /// The JSON of the value with every element of an object or a list on a
    /// line of its own, `indent` once more for each level, and a space after
    /// each `:`; an empty object or list stays `{}` or `[]`. An empty
    /// `indent` is the compact form of [`Value::to_json`].
    pub fn to_json_indented(
        &self,
        enums: &HashMap<String, IrEnumDef>,
        indent: &str,
    ) -> Result<String, String> {
        let compact = self.to_json(enums)?;
        if indent.is_empty() {
            return Ok(compact);
        }
        let mut out = String::with_capacity(compact.len() * 2);
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        let mut chars = compact.chars().peekable();
        let new_line = |out: &mut String, depth: usize| {
            out.push('\n');
            for _ in 0..depth {
                out.push_str(indent);
            }
        };
        while let Some(c) = chars.next() {
            if in_string {
                out.push(c);
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
                continue;
            }
            match c {
                '"' => {
                    in_string = true;
                    out.push(c);
                }
                '{' | '[' => {
                    out.push(c);
                    if matches!(chars.peek(), Some('}' | ']')) {
                        out.push(chars.next().unwrap_or(c));
                    } else {
                        depth += 1;
                        new_line(&mut out, depth);
                    }
                }
                '}' | ']' => {
                    depth = depth.saturating_sub(1);
                    new_line(&mut out, depth);
                    out.push(c);
                }
                ',' => {
                    out.push(c);
                    new_line(&mut out, depth);
                }
                ':' => out.push_str(": "),
                c if c.is_whitespace() => {}
                _ => out.push(c),
            }
        }
        Ok(out)
    }

    fn write_json(
        &self,
        out: &mut String,
        enums: &HashMap<String, IrEnumDef>,
    ) -> Result<(), String> {
        self.emit(&mut JsonText(out), enums)
    }

    /// Writes the value for a leaf library that speaks the wire format of
    /// `rsc-leaf-sdk`: the shape of [`Value::to_json`], with `Bytes` as one
    /// raw block and a `Float` that is not a number as it is.
    pub fn write_wire(
        &self,
        writer: &mut rsc_leaf_sdk::wire::Writer,
        enums: &HashMap<String, IrEnumDef>,
    ) -> Result<(), String> {
        self.emit(&mut Wire(writer), enums)
    }

    /// The JSON shape of the value, written into `sink`.
    fn emit<S: JsonSink>(
        &self,
        sink: &mut S,
        enums: &HashMap<String, IrEnumDef>,
    ) -> Result<(), String> {
        match self {
            Value::Lazy(field) => field.settle()?.emit(sink, enums)?,
            Value::Unit | Value::Option(None) => sink.null(),
            Value::Option(Some(v)) => v.emit(sink, enums)?,
            Value::Bool(b) => sink.bool(*b),
            Value::Int(n) => sink.int(*n),
            Value::Float(n) => sink.float(*n)?,
            Value::Decimal(d) => sink.string(&d.to_string()),
            Value::BigInt(n) => sink.string(&n.to_string()),
            Value::String(s) => sink.string(s),
            Value::DateTime(ts) => sink.string(&time::format_iso(*ts)),
            Value::Duration(d) => sink.string(&time::format_duration(*d)),
            Value::Date(days) => sink.string(&time::format_date(*days)),
            Value::Zone(zone) => sink.string(&zone.name),
            Value::Html(h) => sink.string(&h.render()),
            Value::Bytes(b) => sink.bytes(b),
            Value::Tuple(vs) | Value::List(vs) => emit_list(vs, sink, enums)?,
            Value::Map(entries) => {
                sink.begin_object(entries.len());
                for (index, (k, v)) in entries.iter().enumerate() {
                    sink.key(index, &k.to_string());
                    v.emit(sink, enums)?;
                }
                sink.end_object();
            }
            Value::Struct(s) => {
                let fields = present_fields(&s.fields, enums);
                sink.begin_object(fields.len());
                emit_fields(&fields, sink, enums, 0)?;
                sink.end_object();
            }
            Value::Enum(e) if e.enum_name == "Json" && !enums.contains_key("Json") => match &e.data
            {
                EnumData::Tuple(vs) if vs.len() == 1 => vs[0].emit(sink, enums)?,
                _ => sink.null(),
            },
            Value::Enum(e) if is_patch_value(e, enums) => match &e.data {
                EnumData::Tuple(vs) if e.variant == JSON_PATCH_SET && vs.len() == 1 => {
                    vs[0].emit(sink, enums)?;
                }
                _ => sink.null(),
            },
            Value::Enum(e) if enums.get(&e.enum_name).is_some_and(IrEnumDef::is_unit_only) => {
                sink.string(&e.variant);
            }
            Value::Enum(e) => match &e.data {
                EnumData::Unit => {
                    sink.begin_object(1);
                    sink.key(0, "type");
                    sink.string(&e.variant);
                    sink.end_object();
                }
                EnumData::Tuple(vs) => {
                    sink.begin_object(2);
                    sink.key(0, "type");
                    sink.string(&e.variant);
                    sink.key(1, "value");
                    emit_list(vs, sink, enums)?;
                    sink.end_object();
                }
                EnumData::Struct(fs) => {
                    let fields = present_fields(fs, enums);
                    sink.begin_object(1 + fields.len());
                    sink.key(0, "type");
                    sink.string(&e.variant);
                    emit_fields(&fields, sink, enums, 1)?;
                    sink.end_object();
                }
            },
            Value::Result { is_ok, val } => {
                sink.begin_object(2);
                sink.key(0, "type");
                sink.string(if *is_ok { "Ok" } else { "Err" });
                sink.key(1, "value");
                val.emit(sink, enums)?;
                sink.end_object();
            }
            Value::Closure(_) => sink.string("<fn>"),
        }
        Ok(())
    }
}

/// Where the JSON shape of a value goes: the text of `to_json`, or the wire
/// of a leaf call. A list is `begin_list`, then `item` before each element,
/// then `end_list`; an object the same with `key` before each value.
trait JsonSink {
    fn null(&mut self);
    fn bool(&mut self, b: bool);
    fn int(&mut self, n: i64);
    fn float(&mut self, n: f64) -> Result<(), String>;
    fn string(&mut self, s: &str);
    fn bytes(&mut self, b: &[u8]);
    fn begin_list(&mut self, len: usize);
    fn item(&mut self, index: usize);
    fn end_list(&mut self);
    fn begin_object(&mut self, len: usize);
    fn key(&mut self, index: usize, key: &str);
    fn end_object(&mut self);
}

struct JsonText<'a>(&'a mut String);

impl JsonSink for JsonText<'_> {
    fn null(&mut self) {
        self.0.push_str("null");
    }
    fn bool(&mut self, b: bool) {
        self.0.push_str(if b { "true" } else { "false" });
    }
    fn int(&mut self, n: i64) {
        self.0.push_str(&n.to_string());
    }
    /// A `Float` that is not a number has no JSON form: the error says
    /// which one it met.
    fn float(&mut self, n: f64) -> Result<(), String> {
        if !n.is_finite() {
            return Err(format!("cannot encode {n} as JSON"));
        }
        self.0.push_str(&n.to_string());
        Ok(())
    }
    fn string(&mut self, s: &str) {
        json_quote_into(s, self.0);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.push_str(&format!("{b:?}"));
    }
    fn begin_list(&mut self, _len: usize) {
        self.0.push('[');
    }
    fn item(&mut self, index: usize) {
        if index > 0 {
            self.0.push(',');
        }
    }
    fn end_list(&mut self) {
        self.0.push(']');
    }
    fn begin_object(&mut self, _len: usize) {
        self.0.push('{');
    }
    fn key(&mut self, index: usize, key: &str) {
        if index > 0 {
            self.0.push(',');
        }
        json_quote_into(key, self.0);
        self.0.push(':');
    }
    fn end_object(&mut self) {
        self.0.push('}');
    }
}

struct Wire<'a>(&'a mut rsc_leaf_sdk::wire::Writer);

impl JsonSink for Wire<'_> {
    fn null(&mut self) {
        self.0.null();
    }
    fn bool(&mut self, b: bool) {
        self.0.bool(b);
    }
    fn int(&mut self, n: i64) {
        self.0.int(n);
    }
    fn float(&mut self, n: f64) -> Result<(), String> {
        self.0.float(n);
        Ok(())
    }
    fn string(&mut self, s: &str) {
        self.0.string(s);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.bytes(b);
    }
    fn begin_list(&mut self, len: usize) {
        self.0.list(len);
    }
    fn item(&mut self, _index: usize) {}
    fn end_list(&mut self) {}
    fn begin_object(&mut self, len: usize) {
        self.0.object(len);
    }
    fn key(&mut self, _index: usize, key: &str) {
        self.0.key(key);
    }
    fn end_object(&mut self) {}
}

fn emit_list<S: JsonSink>(
    values: &[Value],
    sink: &mut S,
    enums: &HashMap<String, IrEnumDef>,
) -> Result<(), String> {
    sink.begin_list(values.len());
    for (index, v) in values.iter().enumerate() {
        sink.item(index);
        v.emit(sink, enums)?;
    }
    sink.end_list();
    Ok(())
}

/// The fields of an object that are written: a `Patch::Absent` field is
/// left out.
fn present_fields<'a>(
    fields: &'a [(String, Value)],
    enums: &HashMap<String, IrEnumDef>,
) -> Vec<&'a (String, Value)> {
    fields
        .iter()
        .filter(|(_, v)| {
            !matches!(v, Value::Enum(e) if e.variant == JSON_PATCH_ABSENT && is_patch_value(e, enums))
        })
        .collect()
}

/// The fields of an object, the first of them at position `first` of its
/// keys.
fn emit_fields<S: JsonSink>(
    fields: &[&(String, Value)],
    sink: &mut S,
    enums: &HashMap<String, IrEnumDef>,
    first: usize,
) -> Result<(), String> {
    for (index, (k, v)) in fields.iter().enumerate() {
        sink.key(first + index, k);
        v.emit(sink, enums)?;
    }
    Ok(())
}

/// Whether `e` is a value of the `Patch<T>` of `std/json`.
fn is_patch_value(e: &EnumVal, enums: &HashMap<String, IrEnumDef>) -> bool {
    enums
        .get(&e.enum_name)
        .is_some_and(|def| is_json_patch(&e.enum_name, &def.variant_order))
}

/// Whether `value` is a value of `ty`, as far as a value shows it: a
/// generic argument, a function or an interface is taken as it is.
fn value_has_type(value: &Value, ty: &Ty) -> bool {
    match (ty, value) {
        (Ty::Unit, Value::Unit)
        | (Ty::Bool, Value::Bool(_))
        | (Ty::Int, Value::Int(_))
        | (Ty::Float, Value::Float(_))
        | (Ty::Decimal, Value::Decimal(_))
        | (Ty::BigInt, Value::BigInt(_))
        | (Ty::String, Value::String(_))
        | (Ty::Bytes, Value::Bytes(_))
        | (Ty::DateTime, Value::DateTime(_))
        | (Ty::Duration, Value::Duration(_))
        | (Ty::Date, Value::Date(_))
        | (Ty::Zone, Value::Zone(_))
        | (Ty::Html, Value::Html(_)) => true,
        (Ty::String | Ty::Bytes, Value::Lazy(lazy)) => lazy.is_text() == matches!(ty, Ty::String),
        (Ty::Json, Value::Enum(e)) => e.enum_name == "Json",
        (Ty::Option(_), Value::Option(None)) => true,
        (Ty::Option(inner), Value::Option(Some(v))) => value_has_type(v, inner),
        (Ty::List(inner), Value::List(items)) => items.iter().all(|v| value_has_type(v, inner)),
        (Ty::Map(key, val), Value::Map(entries)) => entries
            .iter()
            .all(|(k, v)| value_has_type(k, key) && value_has_type(v, val)),
        (Ty::Tuple(parts), Value::Tuple(items)) => {
            parts.len() == items.len()
                && parts
                    .iter()
                    .zip(items.iter())
                    .all(|(t, v)| value_has_type(v, t))
        }
        (Ty::Result(ok, err), Value::Result { is_ok, val }) => {
            value_has_type(val, if *is_ok { ok } else { err })
        }
        (Ty::Struct { name, .. }, Value::Struct(s)) => s.name == *name,
        (Ty::Enum { name, .. }, Value::Enum(e)) => e.enum_name == *name,
        (
            Ty::SqlParam
            | Ty::Interface { .. }
            | Ty::Fn { .. }
            | Ty::Param(_)
            | Ty::Dynamic
            | Ty::Var(_)
            | Ty::Never
            | Ty::Error,
            _,
        ) => true,
        _ => false,
    }
}

/// `s` as a JSON string: `"`, `\\` and the common control characters with
/// a backslash, every other control character as `\u00XX`.
fn json_quote_into(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", control as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

// ============================================================================
// 2. Register Bytecode Instruction Set (`Instr`) & Bytecode Compiler
// ============================================================================

#[derive(Debug, Clone)]
pub enum Instr {
    LoadConst {
        dst: Reg,
        val: Value,
    },
    Move {
        dst: Reg,
        src: Reg,
    },
    UnaryNeg {
        dst: Reg,
        src: Reg,
    },
    UnaryNot {
        dst: Reg,
        src: Reg,
    },
    Binary {
        dst: Reg,
        op: IrBinOp,
        lhs: Reg,
        rhs: Reg,
    },
    Concat {
        dst: Reg,
        srcs: Vec<Reg>,
    },
    /// The value of `src` moved into `dst`, with `Unit` left behind: the
    /// receiver of `x = x.method(...)`, which nothing reads before the call
    /// writes `x` again.
    TakeVar {
        dst: Reg,
        src: Reg,
    },
    /// The value at a field of a variable moved into `dst`: the receiver of
    /// `x.f = x.f.method(...)`.
    TakePlace {
        dst: Reg,
        root: Reg,
        path: Vec<LValueStep>,
    },
    /// `text = "${text}..."`: the rest of the parts appended to the text in
    /// `dst`, in place when no other value shares it.
    AppendText {
        dst: Reg,
        srcs: Vec<Reg>,
    },
    MakeTuple {
        dst: Reg,
        elems: Vec<Reg>,
    },
    MakeList {
        dst: Reg,
        elems: Vec<Reg>,
    },
    /// The `Int`s from `start` up to, not including, `end`, as a list.
    MakeRange {
        dst: Reg,
        start: Reg,
        end: Reg,
    },
    ListPush {
        list_reg: Reg,
        val_reg: Reg,
    },
    ListLen {
        dst: Reg,
        list_reg: Reg,
    },
    ListGetRaw {
        dst: Reg,
        list_reg: Reg,
        idx_reg: Reg,
    },
    MakeMap {
        dst: Reg,
        entries: Vec<(Reg, Reg)>,
    },
    MakeStruct {
        dst: Reg,
        name: String,
        fields: Vec<(String, Reg)>,
    },
    MakeEnum {
        dst: Reg,
        enum_name: String,
        variant: String,
        kind: CompiledEnumPayload,
    },
    MakeOption {
        dst: Reg,
        inner: Option<Reg>,
    },
    MakeResult {
        dst: Reg,
        is_ok: bool,
        val: Reg,
    },
    MakeHtml {
        dst: Reg,
        tag: String,
        attrs: Vec<(String, Reg, bool)>,
        children: Vec<CompiledHtmlChild>,
    },
    MakeClosure {
        dst: Reg,
        func_id: FuncId,
        captures: Vec<Reg>,
    },
    GetField {
        dst: Reg,
        base: Reg,
        field: String,
    },
    SetField {
        obj_reg: Reg,
        path: Vec<LValueStep>,
        val: Reg,
    },
    Index {
        dst: Reg,
        base: Reg,
        index: Reg,
    },
    IndexExisting {
        dst: Reg,
        base: Reg,
        index: Reg,
    },
    Jump {
        target: usize,
    },
    JumpIfFalse {
        cond: Reg,
        target: usize,
    },
    /// Pattern match test: if `scrut` matches `pattern`, writes extracted bindings into `bind_regs`
    /// and continues; otherwise jumps to `fail_target`.
    TryMatch {
        scrut: Reg,
        pattern: IrPattern,
        bind_regs: Vec<Reg>,
        fail_target: usize,
    },
    TryUnwrap {
        dst: Reg,
        src: Reg,
        in_test: bool,
    },
    CallFn {
        dst: Reg,
        func_id: FuncId,
        args: Vec<Reg>,
    },
    CallValue {
        dst: Reg,
        callee: Reg,
        args: Vec<Reg>,
    },
    CallBuiltin {
        dst: Reg,
        group: String,
        method: String,
        type_arg: Option<Ty>,
        args: Vec<Reg>,
        writeback_reg: Option<(Reg, Vec<LValueStep>)>,
    },
    CallMethodByName {
        dst: Reg,
        method: String,
        receiver: Reg,
        args: Vec<Reg>,
        writeback_reg: Option<(Reg, Vec<LValueStep>)>,
        /// The receiver is not in `receiver` but taken out of the place
        /// `writeback_reg` names for the call and put back after it.
        in_place: bool,
    },
    CallCapability {
        dst: Reg,
        cap: String,
        method: String,
        type_arg: Option<Ty>,
        ret_ty: Option<Ty>,
        args: Vec<Reg>,
    },
    PushMock {
        capability: String,
        handlers: Vec<(String, Reg)>,
        /// Per handler, the register of this function that each of its
        /// captures was copied from (`None` for a name without a register).
        capture_sources: Vec<Vec<Option<Reg>>>,
        /// Registers of this function that a handler changes.
        shared: Vec<Reg>,
    },
    PopMock,
    Return {
        src: Reg,
    },
    /// Coverage point `point` ran: emitted only for a program lowered for
    /// `rsc test --cover`.
    Cover {
        point: usize,
    },
}

impl Instr {
    /// For an instruction that may run other RustScript code (and with it a
    /// mock handler): the registers it writes itself once that code is done.
    fn registers_written_by_a_call(&self) -> Option<[Option<Reg>; 2]> {
        match self {
            Instr::CallFn { dst, .. }
            | Instr::CallValue { dst, .. }
            | Instr::CallCapability { dst, .. } => Some([Some(*dst), None]),
            Instr::CallBuiltin {
                dst, writeback_reg, ..
            }
            | Instr::CallMethodByName {
                dst, writeback_reg, ..
            } => Some([Some(*dst), writeback_reg.as_ref().map(|(reg, _)| *reg)]),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum CompiledEnumPayload {
    Unit,
    Tuple(Vec<Reg>),
    Struct(Vec<(String, Reg)>),
}

#[derive(Debug, Clone)]
pub enum CompiledHtmlChild {
    Text(String),
    Expr(Reg),
}

#[derive(Debug, Clone)]
pub enum LValueStep {
    Field(String),
    Index(Reg),
}

#[derive(Debug, Clone)]
pub struct BytecodeChunk {
    pub id: FuncId,
    pub name: String,
    pub param_count: usize,
    pub num_regs: usize,
    pub mutates_self: bool,
    pub code: Vec<Instr>,
    /// Where each instruction stands in the source, where that is known.
    pub spans: Vec<Option<rsc_diagnostics::Span>>,
}

#[derive(Debug, Clone)]
pub struct CompiledProgram {
    pub chunks: Vec<BytecodeChunk>,
    pub fn_by_name: HashMap<String, FuncId>,
    pub method_lookup: HashMap<(String, String), (FuncId, bool)>,
    pub structs: HashMap<String, IrStructDef>,
    pub enums: HashMap<String, IrEnumDef>,
    pub tests: Vec<(String, FuncId)>,
    pub entry_fn: Option<FuncId>,
    /// Where each coverage point stands, and whether it has run, shared by
    /// every VM of the program. Both are empty without coverage.
    pub cover_points: Vec<rsc_diagnostics::Span>,
    pub cover_hits: Arc<[AtomicBool]>,
}

impl CompiledProgram {
    /// The coverage points with whether each ran so far.
    pub fn coverage(&self) -> Vec<(rsc_diagnostics::Span, bool)> {
        self.cover_points
            .iter()
            .zip(self.cover_hits.iter())
            .map(|(span, hit)| (*span, hit.load(Ordering::Relaxed)))
            .collect()
    }
}

impl CompiledProgram {
    /// The names of the tests that call `fuzz`, in their body or in a
    /// function written inside it.
    pub fn tests_calling_fuzz(&self) -> Vec<String> {
        self.tests
            .iter()
            .filter(|(_, fid)| self.calls_fuzz(*fid, &mut HashSet::new()))
            .map(|(name, _)| name.clone())
            .collect()
    }

    fn calls_fuzz(&self, fid: FuncId, seen: &mut HashSet<FuncId>) -> bool {
        if !seen.insert(fid) {
            return false;
        }
        self.chunks[fid].code.iter().any(|instr| match instr {
            Instr::CallBuiltin { group, method, .. } => group == "Core" && method == "fuzz",
            Instr::MakeClosure { func_id, .. } => self.calls_fuzz(*func_id, seen),
            _ => false,
        })
    }
}

pub fn compile_program(ir: &IrProgram) -> CompiledProgram {
    let mut method_lookup = HashMap::new();
    for (fq, &fid) in &ir.fn_by_name {
        if let Some((ty_name, m_name)) = fq.split_once("::") {
            method_lookup.insert(
                (ty_name.to_string(), m_name.to_string()),
                (fid, ir.functions[fid].mutates_self),
            );
        }
    }

    let changing_methods: HashSet<String> = BUILTIN_CHANGING_METHODS
        .iter()
        .map(|name| (*name).to_string())
        .chain(
            method_lookup
                .iter()
                .filter(|(_, (_, mutates))| *mutates)
                .map(|((_, name), _)| name.clone()),
        )
        .collect();
    let chunks = ir
        .functions
        .iter()
        .map(|func| compile_function(func, &changing_methods))
        .collect();
    let tests = ir
        .tests
        .iter()
        .map(|t| (t.name.clone(), t.func_id))
        .collect();

    CompiledProgram {
        chunks,
        fn_by_name: ir.fn_by_name.clone(),
        method_lookup,
        structs: ir.structs.clone(),
        enums: ir.enums.clone(),
        tests,
        entry_fn: ir.entry_fn,
        cover_points: ir.cover_points.clone(),
        cover_hits: ir
            .cover_points
            .iter()
            .map(|_| AtomicBool::new(false))
            .collect(),
    }
}

struct LoopPatch {
    break_jumps: Vec<usize>,
    continue_jumps: Vec<usize>,
}

struct FnCompiler<'a> {
    /// The names of the methods that may change their receiver: the
    /// built-in ones of a list and a map, and every `mut self` method.
    changing_methods: &'a HashSet<String>,
    next_reg: Reg,
    scopes: Vec<HashMap<String, Reg>>,
    code: Vec<Instr>,
    spans: Vec<Option<rsc_diagnostics::Span>>,
    current_span: Option<rsc_diagnostics::Span>,
    loops: Vec<LoopPatch>,
}

fn compile_function(func: &IrFunction, changing_methods: &HashSet<String>) -> BytecodeChunk {
    let mut c = FnCompiler {
        changing_methods,
        next_reg: 0,
        scopes: vec![HashMap::new()],
        code: Vec::new(),
        spans: Vec::new(),
        current_span: None,
        loops: Vec::new(),
    };

    // Calling convention: params occupy `r0..rP`, followed by captured closure variables `rP..r(P+C)`
    for p in &func.params {
        let r = c.alloc_reg();
        c.bind_var(p.clone(), r);
    }
    for cap in &func.captures {
        let r = c.alloc_reg();
        c.bind_var(cap.clone(), r);
    }

    let ret_reg = c.alloc_reg();
    c.compile_expr(&func.body, ret_reg);
    c.emit(Instr::Return { src: ret_reg });

    BytecodeChunk {
        id: func.id,
        name: func.name.clone(),
        param_count: func.params.len(),
        num_regs: c.next_reg as usize,
        mutates_self: func.mutates_self,
        code: c.code,
        spans: c.spans,
    }
}

impl FnCompiler<'_> {
    fn alloc_reg(&mut self) -> Reg {
        let r = self.next_reg;
        self.next_reg += 1;
        r
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn bind_var(&mut self, name: String, reg: Reg) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name, reg);
        }
    }

    fn lookup_var(&self, name: &str) -> Option<Reg> {
        for s in self.scopes.iter().rev() {
            if let Some(&r) = s.get(name) {
                return Some(r);
            }
        }
        None
    }

    fn emit(&mut self, instr: Instr) -> usize {
        let idx = self.code.len();
        self.code.push(instr);
        self.spans.push(self.current_span);
        idx
    }

    fn patch_jump(&mut self, instr_idx: usize, target: usize) {
        match &mut self.code[instr_idx] {
            Instr::Jump { target: t }
            | Instr::JumpIfFalse { target: t, .. }
            | Instr::TryMatch { fail_target: t, .. } => *t = target,
            _ => unreachable!("cannot patch non-jump instruction"),
        }
    }

    fn compile_lvalue(&mut self, lv: &IrLValue) -> Option<(Reg, Vec<LValueStep>)> {
        match lv {
            IrLValue::Var(name) => Some((self.lookup_var(name)?, Vec::new())),
            IrLValue::Field { base, field } => {
                let (root, mut steps) = self.compile_lvalue(base)?;
                steps.push(LValueStep::Field(field.clone()));
                Some((root, steps))
            }
            IrLValue::Index { base, index } => {
                let (root, mut steps) = self.compile_lvalue(base)?;
                let idx_reg = self.alloc_reg();
                self.compile_expr(index, idx_reg);
                steps.push(LValueStep::Index(idx_reg));
                Some((root, steps))
            }
        }
    }

    fn compile_expr(&mut self, expr: &IrExpr, dst: Reg) {
        match expr {
            IrExpr::Unit => {
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::Unit,
                });
            }
            IrExpr::Bool(b) => {
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::Bool(*b),
                });
            }
            IrExpr::Int(n) => {
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::Int(*n),
                });
            }
            IrExpr::Float(v) => {
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::Float(*v),
                });
            }
            IrExpr::Decimal(d) => {
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::Decimal(*d),
                });
            }
            IrExpr::String(s) => {
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::String(Arc::new(s.clone())),
                });
            }
            IrExpr::Var(name) => {
                if let Some(src) = self.lookup_var(name) {
                    if src != dst {
                        self.emit(Instr::Move { dst, src });
                    }
                } else {
                    self.emit(Instr::LoadConst {
                        dst,
                        val: Value::Unit,
                    });
                }
            }
            IrExpr::MakeTuple(es) => {
                let mut regs = Vec::with_capacity(es.len());
                for e in es {
                    let r = self.alloc_reg();
                    self.compile_expr(e, r);
                    regs.push(r);
                }
                self.emit(Instr::MakeTuple { dst, elems: regs });
            }
            IrExpr::MakeList(es) => {
                let mut regs = Vec::with_capacity(es.len());
                for e in es {
                    let r = self.alloc_reg();
                    self.compile_expr(e, r);
                    regs.push(r);
                }
                self.emit(Instr::MakeList { dst, elems: regs });
            }
            IrExpr::MakeMap(kvs) => {
                let mut entries = Vec::with_capacity(kvs.len());
                for (k, v) in kvs {
                    let kr = self.alloc_reg();
                    let vr = self.alloc_reg();
                    self.compile_expr(k, kr);
                    self.compile_expr(v, vr);
                    entries.push((kr, vr));
                }
                self.emit(Instr::MakeMap { dst, entries });
            }
            IrExpr::MakeStruct { name, fields } => {
                let mut f_regs = Vec::with_capacity(fields.len());
                for (fname, fe) in fields {
                    let r = self.alloc_reg();
                    self.compile_expr(fe, r);
                    f_regs.push((fname.clone(), r));
                }
                self.emit(Instr::MakeStruct {
                    dst,
                    name: name.clone(),
                    fields: f_regs,
                });
            }
            IrExpr::MakeEnum {
                enum_name,
                variant,
                payload,
            } => {
                let kind = match payload {
                    IrEnumPayload::Unit => CompiledEnumPayload::Unit,
                    IrEnumPayload::Tuple(es) => {
                        let mut rs = Vec::with_capacity(es.len());
                        for e in es {
                            let r = self.alloc_reg();
                            self.compile_expr(e, r);
                            rs.push(r);
                        }
                        CompiledEnumPayload::Tuple(rs)
                    }
                    IrEnumPayload::Struct(fs) => {
                        let mut rs = Vec::with_capacity(fs.len());
                        for (k, e) in fs {
                            let r = self.alloc_reg();
                            self.compile_expr(e, r);
                            rs.push((k.clone(), r));
                        }
                        CompiledEnumPayload::Struct(rs)
                    }
                };
                self.emit(Instr::MakeEnum {
                    dst,
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    kind,
                });
            }
            IrExpr::MakeOption(inner) => {
                let ir = inner.as_ref().map(|e| {
                    let r = self.alloc_reg();
                    self.compile_expr(e, r);
                    r
                });
                self.emit(Instr::MakeOption { dst, inner: ir });
            }
            IrExpr::MakeResult { is_ok, val } => {
                let vr = self.alloc_reg();
                self.compile_expr(val, vr);
                self.emit(Instr::MakeResult {
                    dst,
                    is_ok: *is_ok,
                    val: vr,
                });
            }
            IrExpr::MakeHtml {
                tag,
                attrs,
                children,
            } => {
                let mut c_attrs = Vec::with_capacity(attrs.len());
                for (k, e, checked_url) in attrs {
                    let r = self.alloc_reg();
                    self.compile_expr(e, r);
                    c_attrs.push((k.clone(), r, *checked_url));
                }
                let mut c_children = Vec::with_capacity(children.len());
                for ch in children {
                    match ch {
                        IrHtmlChild::Text(s) => c_children.push(CompiledHtmlChild::Text(s.clone())),
                        IrHtmlChild::Expr(e) => {
                            let r = self.alloc_reg();
                            self.compile_expr(e, r);
                            c_children.push(CompiledHtmlChild::Expr(r));
                        }
                    }
                }
                self.emit(Instr::MakeHtml {
                    dst,
                    tag: tag.clone(),
                    attrs: c_attrs,
                    children: c_children,
                });
            }
            IrExpr::MakeClosure { func_id, captures } => {
                let cap_regs = captures
                    .iter()
                    .map(|name| self.lookup_var(name).unwrap_or(0))
                    .collect();
                self.emit(Instr::MakeClosure {
                    dst,
                    func_id: *func_id,
                    captures: cap_regs,
                });
            }
            IrExpr::Unary { op, expr: inner } => {
                let sr = self.alloc_reg();
                self.compile_expr(inner, sr);
                match op {
                    IrUnaryOp::Neg => self.emit(Instr::UnaryNeg { dst, src: sr }),
                    IrUnaryOp::Not => self.emit(Instr::UnaryNot { dst, src: sr }),
                };
            }
            IrExpr::Range { start, end } => {
                let start_reg = self.alloc_reg();
                self.compile_expr(start, start_reg);
                let end_reg = self.alloc_reg();
                self.compile_expr(end, end_reg);
                self.emit(Instr::MakeRange {
                    dst,
                    start: start_reg,
                    end: end_reg,
                });
            }
            IrExpr::Located { span, expr } => {
                let outer = self.current_span.replace(*span);
                self.compile_expr(expr, dst);
                self.current_span = outer;
            }
            IrExpr::Binary { op, lhs, rhs } => {
                // Short-circuit `&&` and `||`
                if *op == IrBinOp::And {
                    self.compile_expr(lhs, dst);
                    let jmp = self.emit(Instr::JumpIfFalse {
                        cond: dst,
                        target: 0,
                    });
                    self.compile_expr(rhs, dst);
                    let end = self.code.len();
                    self.patch_jump(jmp, end);
                    return;
                }
                if *op == IrBinOp::Or {
                    let cond = self.alloc_reg();
                    self.compile_expr(lhs, cond);
                    let not_cond = self.alloc_reg();
                    self.emit(Instr::UnaryNot {
                        dst: not_cond,
                        src: cond,
                    });
                    self.emit(Instr::Move { dst, src: cond });
                    let jmp = self.emit(Instr::JumpIfFalse {
                        cond: not_cond,
                        target: 0,
                    });
                    self.compile_expr(rhs, dst);
                    let end = self.code.len();
                    self.patch_jump(jmp, end);
                    return;
                }
                let lr = self.alloc_reg();
                let rr = self.alloc_reg();
                self.compile_expr(lhs, lr);
                self.compile_expr(rhs, rr);
                self.emit(Instr::Binary {
                    dst,
                    op: *op,
                    lhs: lr,
                    rhs: rr,
                });
            }
            IrExpr::Concat(parts) => {
                let mut srcs = Vec::with_capacity(parts.len());
                for p in parts {
                    let r = self.alloc_reg();
                    self.compile_expr(p, r);
                    srcs.push(r);
                }
                self.emit(Instr::Concat { dst, srcs });
            }
            IrExpr::GetField { base, field } => {
                let br = self.read_in_place(base, &IrExpr::Unit);
                self.emit(Instr::GetField {
                    dst,
                    base: br,
                    field: field.clone(),
                });
            }
            IrExpr::Index { base, index } => {
                let br = self.read_in_place(base, index);
                let ir = self.alloc_reg();
                self.compile_expr(index, ir);
                self.emit(Instr::Index {
                    dst,
                    base: br,
                    index: ir,
                });
            }
            IrExpr::IndexExisting { base, index } => {
                let br = self.read_in_place(base, index);
                let ir = self.alloc_reg();
                self.compile_expr(index, ir);
                self.emit(Instr::IndexExisting {
                    dst,
                    base: br,
                    index: ir,
                });
            }
            IrExpr::CallFn { func_id, args } => {
                let arg_regs = self.compile_args(args);
                self.emit(Instr::CallFn {
                    dst,
                    func_id: *func_id,
                    args: arg_regs,
                });
            }
            IrExpr::CallValue { callee, args } => {
                let cr = self.alloc_reg();
                self.compile_expr(callee, cr);
                let arg_regs = self.compile_args(args);
                self.emit(Instr::CallValue {
                    dst,
                    callee: cr,
                    args: arg_regs,
                });
            }
            IrExpr::CallBuiltin {
                group,
                method,
                type_arg,
                args,
                writeback,
            } => {
                let wb = writeback.as_ref().and_then(|lv| self.compile_lvalue(lv));
                let arg_regs = self.compile_args(args);
                self.emit(Instr::CallBuiltin {
                    dst,
                    group: group.clone(),
                    method: method.clone(),
                    type_arg: type_arg.clone(),
                    args: arg_regs,
                    writeback_reg: wb,
                });
            }
            // The lowering calls every method by name (`CallMethodByName`),
            // which also writes a changed receiver back; this form is kept
            // as a plain call of the method's function.
            IrExpr::CallMethod {
                method_func_id,
                receiver,
                args,
                ..
            } => {
                let recv_reg = self.alloc_reg();
                self.compile_expr(receiver, recv_reg);
                let mut call_args = vec![recv_reg];
                call_args.extend(self.compile_args(args));
                self.emit(Instr::CallFn {
                    dst,
                    func_id: *method_func_id,
                    args: call_args,
                });
            }
            IrExpr::CallMethodByName {
                method,
                receiver,
                writeback,
                args,
                ..
            } => {
                let wb = writeback.as_ref().and_then(|lv| self.compile_lvalue(lv));
                let in_place = wb.is_some()
                    && self.changing_methods.contains(method)
                    && writeback
                        .as_ref()
                        .is_some_and(|place| no_argument_assigns_the_place(place, args));
                let recv_reg = self.alloc_reg();
                if !in_place {
                    self.compile_expr(receiver, recv_reg);
                }
                let arg_regs = self.compile_args(args);
                self.emit(Instr::CallMethodByName {
                    dst,
                    method: method.clone(),
                    receiver: recv_reg,
                    args: arg_regs,
                    writeback_reg: wb,
                    in_place,
                });
            }
            IrExpr::CallCapability {
                cap,
                method,
                type_arg,
                ret_ty,
                args,
            } => {
                let arg_regs = self.compile_args(args);
                self.emit(Instr::CallCapability {
                    dst,
                    cap: cap.clone(),
                    method: method.clone(),
                    type_arg: type_arg.clone(),
                    ret_ty: ret_ty.clone(),
                    args: arg_regs,
                });
            }
            IrExpr::Seq(stmts, tail) => {
                self.push_scope();
                for s in stmts {
                    match s {
                        IrStmt::Let { name, value } => {
                            let r = self.alloc_reg();
                            self.compile_expr(value, r);
                            self.bind_var(name.clone(), r);
                        }
                        IrStmt::Assign { target, value } => {
                            if let Some((root_reg, steps)) = self.compile_lvalue(target) {
                                if let Some(rest) = appended_parts(target, value) {
                                    let srcs = rest
                                        .iter()
                                        .map(|part| {
                                            let r = self.alloc_reg();
                                            self.compile_expr(part, r);
                                            r
                                        })
                                        .collect();
                                    self.emit(Instr::AppendText {
                                        dst: root_reg,
                                        srcs,
                                    });
                                } else if steps.is_empty()
                                    && let Some((span, method, args)) =
                                        rebuilt_by_a_method(target, value)
                                {
                                    let outer = match span {
                                        Some(span) => self.current_span.replace(span),
                                        None => self.current_span,
                                    };
                                    let recv_reg = self.alloc_reg();
                                    self.emit(Instr::TakeVar {
                                        dst: recv_reg,
                                        src: root_reg,
                                    });
                                    let arg_regs = self.compile_args(args);
                                    self.emit(Instr::CallMethodByName {
                                        dst: root_reg,
                                        method: method.to_string(),
                                        receiver: recv_reg,
                                        args: arg_regs,
                                        writeback_reg: None,
                                        in_place: false,
                                    });
                                    self.current_span = outer;
                                } else if steps.is_empty() {
                                    self.compile_expr(value, root_reg);
                                } else if let Some((span, method, args)) =
                                    rebuilt_by_a_method(target, value)
                                {
                                    let outer = match span {
                                        Some(span) => self.current_span.replace(span),
                                        None => self.current_span,
                                    };
                                    let recv_reg = self.alloc_reg();
                                    self.emit(Instr::TakePlace {
                                        dst: recv_reg,
                                        root: root_reg,
                                        path: steps.clone(),
                                    });
                                    let arg_regs = self.compile_args(args);
                                    let val_reg = self.alloc_reg();
                                    self.emit(Instr::CallMethodByName {
                                        dst: val_reg,
                                        method: method.to_string(),
                                        receiver: recv_reg,
                                        args: arg_regs,
                                        writeback_reg: None,
                                        in_place: false,
                                    });
                                    self.emit(Instr::SetField {
                                        obj_reg: root_reg,
                                        path: steps,
                                        val: val_reg,
                                    });
                                    self.current_span = outer;
                                } else {
                                    let val_reg = self.alloc_reg();
                                    self.compile_expr(value, val_reg);
                                    self.emit(Instr::SetField {
                                        obj_reg: root_reg,
                                        path: steps,
                                        val: val_reg,
                                    });
                                }
                            }
                        }
                        IrStmt::Expr(e) => {
                            let tmp = self.alloc_reg();
                            self.compile_expr(e, tmp);
                        }
                    }
                }
                self.compile_expr(tail, dst);
                self.pop_scope();
            }
            IrExpr::If {
                cond,
                then_br,
                else_br,
            } => {
                let cr = self.alloc_reg();
                self.compile_expr(cond, cr);
                let jmp_else = self.emit(Instr::JumpIfFalse {
                    cond: cr,
                    target: 0,
                });
                self.compile_expr(then_br, dst);
                let jmp_end = self.emit(Instr::Jump { target: 0 });
                let else_pos = self.code.len();
                self.patch_jump(jmp_else, else_pos);
                self.compile_expr(else_br, dst);
                let end_pos = self.code.len();
                self.patch_jump(jmp_end, end_pos);
            }
            IrExpr::ForLoop {
                iter,
                binding,
                body,
                collect_list,
            } => self.compile_for_loop(iter, binding, body, *collect_list, dst),
            IrExpr::Match { scrutinee, arms } => self.compile_match(scrutinee, arms, dst),
            IrExpr::Mock {
                capability,
                handlers,
                shared,
                body,
            } => {
                let mut h_regs = Vec::with_capacity(handlers.len());
                let mut capture_sources = Vec::with_capacity(handlers.len());
                for (m_name, cl_expr) in handlers {
                    let r = self.alloc_reg();
                    self.compile_expr(cl_expr, r);
                    h_regs.push((m_name.clone(), r));
                    capture_sources.push(match cl_expr {
                        IrExpr::MakeClosure { captures, .. } => {
                            captures.iter().map(|name| self.lookup_var(name)).collect()
                        }
                        _ => Vec::new(),
                    });
                }
                self.emit(Instr::PushMock {
                    capability: capability.clone(),
                    handlers: h_regs,
                    capture_sources,
                    shared: shared
                        .iter()
                        .filter_map(|name| self.lookup_var(name))
                        .collect(),
                });
                self.compile_expr(body, dst);
                self.emit(Instr::PopMock);
            }
            IrExpr::Try {
                expr: inner,
                in_test,
            } => {
                let sr = self.alloc_reg();
                self.compile_expr(inner, sr);
                self.emit(Instr::TryUnwrap {
                    dst,
                    src: sr,
                    in_test: *in_test,
                });
            }
            IrExpr::Return(val) => {
                let sr = self.alloc_reg();
                self.compile_expr(val, sr);
                self.emit(Instr::Return { src: sr });
            }
            IrExpr::Break => {
                let j = self.emit(Instr::Jump { target: 0 });
                if let Some(lp) = self.loops.last_mut() {
                    lp.break_jumps.push(j);
                }
            }
            IrExpr::Continue => {
                let j = self.emit(Instr::Jump { target: 0 });
                if let Some(lp) = self.loops.last_mut() {
                    lp.continue_jumps.push(j);
                }
            }
            IrExpr::Cover(point) => {
                self.emit(Instr::Cover { point: *point });
                self.emit(Instr::LoadConst {
                    dst,
                    val: Value::Unit,
                });
            }
        }
    }

    /// The register of `base` for an instruction that only reads it: the
    /// variable's own register when `base` is a variable that `later` does
    /// not assign, so no copy of the value stays behind in a register of its
    /// own (a copy would make the next change of a list copy it whole).
    fn read_in_place(&mut self, base: &IrExpr, later: &IrExpr) -> Reg {
        if let IrExpr::Var(name) = base
            && let Some(reg) = self.lookup_var(name)
            && !collect_written_vars(later).contains(name)
        {
            return reg;
        }
        let reg = self.alloc_reg();
        self.compile_expr(base, reg);
        reg
    }

    fn compile_args(&mut self, args: &[IrExpr]) -> Vec<Reg> {
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            let r = self.alloc_reg();
            self.compile_expr(a, r);
            out.push(r);
        }
        out
    }

    fn compile_for_loop(
        &mut self,
        iter: &IrExpr,
        binding: &IrPattern,
        body: &IrExpr,
        collect_list: bool,
        dst: Reg,
    ) {
        // A loop over `start..end` counts from `start` to `end` itself, so no
        // list is built however far apart the two are. Any other iterable is
        // walked by index from 0 to its length.
        let iter_reg = self.alloc_reg();
        let len_reg = self.alloc_reg();
        let idx_reg = self.alloc_reg();
        let counts_a_range = if let IrExpr::Range { start, end } = iter {
            self.compile_expr(start, idx_reg);
            self.compile_expr(end, len_reg);
            true
        } else {
            self.compile_expr(iter, iter_reg);
            self.emit(Instr::ListLen {
                dst: len_reg,
                list_reg: iter_reg,
            });
            self.emit(Instr::LoadConst {
                dst: idx_reg,
                val: Value::Int(0),
            });
            false
        };
        let one_reg = self.alloc_reg();
        self.emit(Instr::LoadConst {
            dst: one_reg,
            val: Value::Int(1),
        });

        if collect_list {
            self.emit(Instr::MakeList {
                dst,
                elems: Vec::new(),
            });
        } else {
            self.emit(Instr::LoadConst {
                dst,
                val: Value::Unit,
            });
        }

        let loop_head = self.code.len();
        let cond_reg = self.alloc_reg();
        self.emit(Instr::Binary {
            dst: cond_reg,
            op: IrBinOp::Lt,
            lhs: idx_reg,
            rhs: len_reg,
        });
        let exit_jmp = self.emit(Instr::JumpIfFalse {
            cond: cond_reg,
            target: 0,
        });

        let elem_reg = self.alloc_reg();
        if counts_a_range {
            self.emit(Instr::Move {
                dst: elem_reg,
                src: idx_reg,
            });
        } else {
            self.emit(Instr::ListGetRaw {
                dst: elem_reg,
                list_reg: iter_reg,
                idx_reg,
            });
        }

        self.push_scope();
        let bind_names = pattern_bind_order(binding);
        let mut bind_regs = Vec::with_capacity(bind_names.len());
        for bname in bind_names {
            let r = self.alloc_reg();
            self.bind_var(bname, r);
            bind_regs.push(r);
        }
        let skip_jmp = self.emit(Instr::TryMatch {
            scrut: elem_reg,
            pattern: binding.clone(),
            bind_regs,
            fail_target: 0,
        });

        self.loops.push(LoopPatch {
            break_jumps: Vec::new(),
            continue_jumps: Vec::new(),
        });

        let body_val = self.alloc_reg();
        self.compile_expr(body, body_val);
        if collect_list {
            self.emit(Instr::ListPush {
                list_reg: dst,
                val_reg: body_val,
            });
        }

        let patch = self.loops.pop().unwrap();
        self.pop_scope();

        let step_pos = self.code.len();
        self.patch_jump(skip_jmp, step_pos);
        for cj in patch.continue_jumps {
            self.patch_jump(cj, step_pos);
        }

        self.emit(Instr::Binary {
            dst: idx_reg,
            op: IrBinOp::Add,
            lhs: idx_reg,
            rhs: one_reg,
        });
        self.emit(Instr::Jump { target: loop_head });

        let after_loop = self.code.len();
        self.patch_jump(exit_jmp, after_loop);
        for bj in patch.break_jumps {
            self.patch_jump(bj, after_loop);
        }
    }

    fn compile_match(&mut self, scrutinee: &IrExpr, arms: &[IrMatchArm], dst: Reg) {
        let scrut_reg = self.alloc_reg();
        self.compile_expr(scrutinee, scrut_reg);
        let mut end_jumps = Vec::with_capacity(arms.len());

        for arm in arms {
            self.push_scope();
            let bind_names = pattern_bind_order(&arm.pattern);
            let mut bind_regs = Vec::with_capacity(bind_names.len());
            for bname in bind_names {
                let r = self.alloc_reg();
                self.bind_var(bname, r);
                bind_regs.push(r);
            }
            let fail_pat = self.emit(Instr::TryMatch {
                scrut: scrut_reg,
                pattern: arm.pattern.clone(),
                bind_regs,
                fail_target: 0,
            });
            let fail_guard = arm.guard.as_ref().map(|g| {
                let gr = self.alloc_reg();
                self.compile_expr(g, gr);
                self.emit(Instr::JumpIfFalse {
                    cond: gr,
                    target: 0,
                })
            });

            self.compile_expr(&arm.body, dst);
            self.pop_scope();

            end_jumps.push(self.emit(Instr::Jump { target: 0 }));
            let next_arm = self.code.len();
            self.patch_jump(fail_pat, next_arm);
            if let Some(fg) = fail_guard {
                self.patch_jump(fg, next_arm);
            }
        }

        let end_pos = self.code.len();
        for ej in end_jumps {
            self.patch_jump(ej, end_pos);
        }
    }
}

fn pattern_bind_order(pat: &IrPattern) -> Vec<String> {
    let mut out = Vec::new();
    fn rec(p: &IrPattern, out: &mut Vec<String>) {
        match p {
            IrPattern::Bind(n) => out.push(n.clone()),
            IrPattern::Tuple(ps) | IrPattern::List { elements: ps, .. } => {
                for sub in ps {
                    rec(sub, out);
                }
            }
            IrPattern::OptionSome(sub) | IrPattern::ResultOk(sub) | IrPattern::ResultErr(sub) => {
                rec(sub, out)
            }
            IrPattern::Enum { payload, .. } => match payload {
                IrEnumPatternPayload::Unit => {}
                IrEnumPatternPayload::Tuple(ps) => {
                    for sub in ps {
                        rec(sub, out);
                    }
                }
                IrEnumPatternPayload::Struct(fs) => {
                    for (_, sub) in fs {
                        rec(sub, out);
                    }
                }
            },
            _ => {}
        }
    }
    rec(pat, &mut out);
    out
}

// ============================================================================
// 3. Register Bytecode Virtual Machine (`Vm`)
// ============================================================================

pub struct CapabilityCallCtx<'a> {
    pub cap: &'a str,
    pub method: &'a str,
    pub type_arg: Option<&'a Ty>,
    pub program: &'a CompiledProgram,
    /// The defaults of every field with a default that a value of
    /// `type_arg` can contain.
    pub field_defaults: &'a FieldDefaults,
    /// The transaction the call runs in: its body, or a `concurrent` task
    /// started inside it.
    pub transaction: Option<TransactionId>,
}

/// One run of a `transaction` body, the same for every task it starts.
pub type TransactionId = u64;

static NEXT_TRANSACTION: AtomicU64 = AtomicU64::new(1);

pub type HostCapabilityHandler =
    Arc<dyn Fn(&CapabilityCallCtx<'_>, &[Value]) -> Result<Value, String> + Send + Sync>;

/// A fresh VM for one request of `Http.serve`: the program, capabilities
/// and mocks of the VM that called it, its own call depth and error place.
pub type RequestVmFactory = Arc<dyn Fn() -> Vm + Send + Sync>;

/// What `Http.serve` hands the host that runs the server: the `HttpServer`
/// value, the handler and where each request gets its VM.
pub struct HttpServeCall {
    pub server: Value,
    pub handler: ClosureVal,
    pub make_vm: RequestVmFactory,
}

/// The host side of `Http.serve`: serves until the program is told to
/// stop and answers with the `Result<(), Error>` of the call.
pub type HttpServeHost = Arc<dyn Fn(HttpServeCall) -> Result<Value, String> + Send + Sync>;

/// A handler of an active `mock`, with the shared variables behind the
/// captures it changes or that another handler changes: `(capture, variable)`.
#[derive(Debug, Clone)]
struct MockHandler {
    closure: Value,
    shared: Vec<(usize, SharedVarId)>,
}

type SharedVarId = u64;

/// Variables that the handlers of a `mock` share with the function the
/// `mock` is written in. A handler runs far down the call stack, so the
/// current value lives here while either side runs.
#[derive(Debug, Default)]
struct SharedVars {
    next_id: SharedVarId,
    values: HashMap<SharedVarId, Value>,
}

/// The shared variables of one running function: which of its registers
/// stand for one, and which of them it introduced itself.
#[derive(Debug, Default)]
struct FrameSharedVars {
    bound: Vec<(Reg, SharedVarId)>,
    introduced: Vec<SharedVarId>,
    /// Set while a call runs: the registers the call itself writes, which
    /// keep their value when the shared variables are read back afterwards.
    reload_except: Option<[Option<Reg>; 2]>,
}

pub struct Vm {
    program: Arc<CompiledProgram>,
    mock_stack: Vec<(String, HashMap<String, MockHandler>)>,
    shared_vars: Arc<Mutex<SharedVars>>,
    /// Held while a handler that uses shared variables runs, so that two
    /// `concurrent` tasks cannot both read a counter before either adds to it.
    shared_handler_lock: Arc<Mutex<()>>,
    in_shared_handler: bool,
    host_caps: HashMap<String, HostCapabilityHandler>,
    builtin_ext: Option<HostCapabilityHandler>,
    /// The capability methods that get a lazy field as it is, to read it
    /// as it arrives; every other host call gets it settled.
    lazy_takers: Vec<(String, String)>,
    call_depth: usize,
    /// The `transaction` whose body runs, if one does.
    transaction: Option<TransactionId>,
    /// The name whose `State.update` or `State.get_or_init` function runs,
    /// if one does: the name stays claimed until the function returns.
    state_claimed: Option<String>,
    /// Where the first run-time error stood in the source: `None` until one
    /// happened, then `Some` of the place, if it is known.
    error_span: Arc<Mutex<Option<Option<rsc_diagnostics::Span>>>>,
    /// The defaults of fields that a decoder has needed so far, computed
    /// once per VM by the functions the IR made for them.
    field_defaults: FieldDefaults,
    /// When the request this VM answers has run out of time: from then on
    /// every capability call stops the program instead of doing its work.
    deadline: Option<std::time::Instant>,
    /// Set by `rsc test --fuzz`: the next `fuzz` call changes its inputs
    /// until then, instead of only trying the seeds.
    fuzz: Option<FuzzSettings>,
    /// What the `fuzz` calls of the running test tried, for its report.
    fuzz_report: Option<FuzzReport>,
    pub stdout: Vec<String>,
    /// What runs the server of `Http.serve`, set by the standard leafs.
    http_server: Option<HttpServeHost>,
    /// Whether this VM answers a request of `Http.serve`, or runs a task
    /// such a VM started: a server cannot start there.
    in_http_handler: bool,
}

/// The default value of a field by type and field: `("Account", "status")`
/// for a struct, `("Event", "Moved.status")` for a struct variant.
pub type FieldDefaults = HashMap<(String, String), Value>;

/// The runtime error of a capability call, or of the commit of a
/// transaction, after the time limit of the request.
pub const TIMED_OUT: &str = "the request ran past its time limit";

/// How deep RustScript calls may nest before the VM stops with a runtime
/// error instead of overflowing the native stack.
pub const MAX_CALL_DEPTH: usize = 1_000;

/// How many elements a range may have when it is used as a list. A larger one
/// stops the program with a runtime error instead of allocating until the
/// machine is out of memory. A `for` loop over a range builds no list and has
/// no such limit.
pub const MAX_RANGE_LIST_LEN: i64 = 10_000_000;

/// Native stack for a thread that runs a VM. One RustScript call takes up to
/// about 35 KiB of native stack in a debug build (a method call; about 3 KiB
/// in a release build), so `MAX_CALL_DEPTH` calls fit with room to spare. The
/// 2 MiB of a default spawned thread would overflow after about 60 calls.
pub const VM_STACK_SIZE: usize = 64 * 1024 * 1024;

thread_local! {
    /// Whether this thread was started with `VM_STACK_SIZE` of native stack.
    static ON_VM_STACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `work` on a fresh thread with `VM_STACK_SIZE` of native stack.
pub fn on_vm_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(VM_STACK_SIZE)
        .spawn(|| {
            ON_VM_STACK.set(true);
            work()
        })
        .expect("failed to spawn a VM thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// A `Float` without a fraction as an `Int`; `None` for `NaN`, an infinity
/// and a value outside the `Int` range.
/// The parts after the first of `text = "${text}..."`, which can be appended
/// to the text in place instead of copying it into a new one each time;
/// `None` when one of them changes `text`, which must not reach the result.
fn appended_parts<'a>(target: &IrLValue, value: &'a IrExpr) -> Option<&'a [IrExpr]> {
    let (IrLValue::Var(name), IrExpr::Concat(parts)) = (target, value) else {
        return None;
    };
    match parts.split_first() {
        Some((IrExpr::Var(first), rest))
            if first == name
                && rest
                    .iter()
                    .all(|part| !collect_written_vars(part).contains(name)) =>
        {
            Some(rest)
        }
        _ => None,
    }
}

fn float_to_int(whole: f64) -> Option<i64> {
    // -2^63 and 2^63 are exact as `f64`; `i64::MAX as f64` is 2^63.
    (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
        .contains(&whole)
        .then_some(whole as i64)
}

/// A transaction the leaf has begun. Dropped before it ended, when the body
/// panicked, it is rolled back, so the database does not stay locked for the
/// callers that wait for it.
struct OpenTransaction {
    cap: String,
    id: TransactionId,
    host: HostCapabilityHandler,
    program: Arc<CompiledProgram>,
    ended: bool,
}

impl OpenTransaction {
    fn step(&self, step: &str) -> Result<Value, String> {
        let ctx = CapabilityCallCtx {
            cap: &self.cap,
            method: step,
            type_arg: None,
            program: &self.program,
            field_defaults: &FieldDefaults::new(),
            transaction: Some(self.id),
        };
        (self.host)(&ctx, &[])
    }

    fn end(mut self, step: &str) -> Result<Value, String> {
        self.ended = true;
        self.step(step)
    }

    fn end_without_a_step(mut self) {
        self.ended = true;
    }
}

impl Drop for OpenTransaction {
    fn drop(&mut self) {
        if !self.ended {
            let _ = self.step("transaction.rollback");
        }
    }
}

/// The variants of `ErrorKind`, the kind of the standard `Error`.
pub const ERROR_KIND_INVALID: &str = "Invalid";
pub const ERROR_KIND_NOT_FOUND: &str = "NotFound";
pub const ERROR_KIND_CONFLICT: &str = "Conflict";
pub const ERROR_KIND_INTERNAL: &str = "Internal";

/// `Error { message, kind }` without a cause, the `Error` every standard
/// module declares; `kind` is a variant of `ErrorKind`.
pub fn std_error_value(message: String, kind: &str) -> Value {
    std_error_value_of(Value::String(Arc::new(message)), kind)
}

/// [`std_error_value`] with the message as a value already made, so that a
/// leaf can keep the `String` it marked.
pub fn std_error_value_of(message: Value, kind: &str) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Error".to_string(),
        fields: vec![
            ("message".to_string(), message),
            (
                "kind".to_string(),
                Value::Enum(Arc::new(EnumVal {
                    enum_name: "ErrorKind".to_string(),
                    variant: kind.to_string(),
                    data: EnumData::Unit,
                })),
            ),
            ("cause".to_string(), Value::Option(None)),
        ],
    }))
}

/// `Err(Error { message })`, with the `Error` every standard module declares.
fn error_result(message: String) -> Value {
    Value::Result {
        is_ok: false,
        val: Box::new(std_error_value(message, ERROR_KIND_INTERNAL)),
    }
}

fn call_depth_error(function: &str) -> String {
    let function = strip_module_prefixes(function.to_string());
    format!(
        "call depth exceeded {MAX_CALL_DEPTH} nested calls in `{function}`; turn the recursion into a `for` loop or `.fold(...)`"
    )
}

/// How many inputs that passed `fuzz` keeps to make new ones from.
const FUZZ_CORPUS_LIMIT: usize = 256;
/// How long `fuzz` shrinks an input that failed before it reports it.
const FUZZ_SHRINK_TIME: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct TestOutcome {
    pub name: String,
    /// `true` for a test that ran to its end or was skipped.
    pub passed: bool,
    /// The reason a test gave to `skip`.
    pub skipped: Option<String>,
    pub error: Option<String>,
    /// Where the run-time error that failed the test stood, if known.
    pub error_span: Option<rsc_diagnostics::Span>,
    /// What `fuzz` tried: set when it changed inputs or an input failed.
    pub fuzz: Option<FuzzReport>,
}

impl Vm {
    pub fn new(program: CompiledProgram) -> Self {
        Self::from_arc(Arc::new(program))
    }

    pub fn from_arc(program: Arc<CompiledProgram>) -> Self {
        Self {
            program,
            mock_stack: Vec::new(),
            shared_vars: Arc::default(),
            shared_handler_lock: Arc::default(),
            in_shared_handler: false,
            host_caps: HashMap::new(),
            builtin_ext: None,
            lazy_takers: Vec::new(),
            call_depth: 0,
            transaction: None,
            state_claimed: None,
            error_span: Arc::default(),
            field_defaults: HashMap::new(),
            deadline: None,
            fuzz: None,
            fuzz_report: None,
            stdout: Vec::new(),
            http_server: None,
            in_http_handler: false,
        }
    }

    fn past_deadline(&self) -> bool {
        self.deadline
            .is_some_and(|deadline| std::time::Instant::now() >= deadline)
    }

    /// Stops the program at the first capability call after `at`, also in
    /// the tasks of `concurrent` it starts: what the server sets for a
    /// request with a time limit.
    pub fn set_deadline(&mut self, at: std::time::Instant) {
        self.deadline = Some(at);
    }

    /// The place in the source of the run-time error that stopped the program.
    pub fn error_span(&self) -> Option<rsc_diagnostics::Span> {
        self.error_span
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .flatten()
    }

    pub fn program(&self) -> &Arc<CompiledProgram> {
        &self.program
    }

    pub fn register_capability(
        &mut self,
        cap_name: impl Into<String>,
        handler: HostCapabilityHandler,
    ) {
        self.host_caps.insert(cap_name.into(), handler);
    }

    /// Lets `cap.method` get a lazy field of its arguments unsettled.
    pub fn pass_lazy_fields_to(&mut self, cap: &str, method: &str) {
        self.lazy_takers.push((cap.to_string(), method.to_string()));
    }

    /// Lets `Http.serve` start a server through `host`.
    pub fn set_http_server_host(&mut self, host: HttpServeHost) {
        self.http_server = Some(host);
    }

    pub fn set_builtin_extension(&mut self, handler: HostCapabilityHandler) {
        self.builtin_ext = Some(handler);
    }

    pub fn has_function(&self, name: &str) -> bool {
        self.program.fn_by_name.contains_key(name)
    }

    /// Runs `work` where `MAX_CALL_DEPTH` nested calls fit on the native
    /// stack: here when this thread was started for a VM, otherwise on a
    /// thread of its own. Every way into the VM from outside goes through
    /// this, so the call depth limit is reached before the stack ends no
    /// matter which thread the caller is on.
    fn on_a_stack_for_the_call_depth<T: Send>(
        &mut self,
        work: impl FnOnce(&mut Self) -> T + Send,
    ) -> T {
        if ON_VM_STACK.get() {
            return work(self);
        }
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(VM_STACK_SIZE)
                .spawn_scoped(scope, || {
                    ON_VM_STACK.set(true);
                    work(self)
                })
                .expect("failed to spawn a VM thread")
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }

    pub fn call_named(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        let Some(&fid) = self.program.fn_by_name.get(name) else {
            return Err(format!("function `{}` is not defined", display_name(name)));
        };
        self.on_a_stack_for_the_call_depth(|vm| vm.call_func(fid, args, &[]))
    }

    pub fn call_closure(&mut self, cl: &ClosureVal, args: &[Value]) -> Result<Value, String> {
        self.on_a_stack_for_the_call_depth(|vm| vm.call_func(cl.func_id, args, &cl.captures))
    }

    pub fn run_main(&mut self) -> Result<Value, String> {
        let Some(entry) = self.program.entry_fn else {
            return Ok(Value::Unit);
        };
        *self.error_span.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.on_a_stack_for_the_call_depth(|vm| vm.call_func(entry, &[], &[]))
    }

    pub fn run_tests(&mut self) -> Vec<TestOutcome> {
        self.run_tests_named("")
    }

    /// Runs the tests whose name contains `part`; `""` runs every test.
    pub fn run_tests_named(&mut self, part: &str) -> Vec<TestOutcome> {
        self.on_a_stack_for_the_call_depth(|vm| vm.run_tests_here(&|name| name.contains(part)))
    }

    /// Runs the test named `name`, its first `fuzz` call trying inputs
    /// made from the seeds until `settings.until` or until one fails.
    pub fn fuzz_test(&mut self, name: &str, settings: FuzzSettings) -> Vec<TestOutcome> {
        self.fuzz = Some(settings);
        let outcomes =
            self.on_a_stack_for_the_call_depth(|vm| vm.run_tests_here(&|test| test == name));
        self.fuzz = None;
        outcomes
    }

    fn run_tests_here(&mut self, selected: &(dyn Fn(&str) -> bool + Sync)) -> Vec<TestOutcome> {
        let tests = self.program.tests.clone();
        let mut results = Vec::with_capacity(tests.len());
        for (name, fid) in tests {
            if !selected(&name) {
                continue;
            }
            self.mock_stack.clear();
            self.fuzz_report = None;
            *self.error_span.lock().unwrap_or_else(|e| e.into_inner()) = None;
            match self.call_func(fid, &[], &[]) {
                Ok(_) => results.push(TestOutcome {
                    name,
                    passed: true,
                    skipped: None,
                    error: None,
                    error_span: None,
                    fuzz: self.fuzz_report.take(),
                }),
                Err(ref err) if let Some(reason) = rsc_diagnostics::skip_reason(err) => {
                    results.push(TestOutcome {
                        name,
                        passed: true,
                        skipped: Some(reason.to_string()),
                        error: None,
                        error_span: None,
                        fuzz: self.fuzz_report.take(),
                    });
                }
                Err(err) => results.push(TestOutcome {
                    name,
                    passed: false,
                    skipped: None,
                    error: Some(err),
                    error_span: self.error_span(),
                    fuzz: self.fuzz_report.take(),
                }),
            }
        }
        results
    }

    fn call_func(
        &mut self,
        func_id: FuncId,
        args: &[Value],
        captures: &[Value],
    ) -> Result<Value, String> {
        let (_, ret) = self.call_func_with_self(func_id, args.to_vec(), captures)?;
        Ok(ret)
    }

    /// Executes `func_id`, returning `(final_r0_for_mut_self, return_value)`.
    /// The arguments are moved into the frame, so a `mut self` receiver
    /// handed over alone can be changed there without copying it.
    fn call_func_with_self(
        &mut self,
        func_id: FuncId,
        args: Vec<Value>,
        captures: &[Value],
    ) -> Result<(Option<Value>, Value), String> {
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(call_depth_error(&self.program.chunks[func_id].name));
        }
        self.call_depth += 1;
        let result = self.run_chunk(func_id, args, captures);
        self.call_depth -= 1;
        result
    }

    fn run_chunk(
        &mut self,
        func_id: FuncId,
        args: Vec<Value>,
        captures: &[Value],
    ) -> Result<(Option<Value>, Value), String> {
        self.run_frame(func_id, args, captures, Vec::new())
    }

    /// Runs `func_id` with some of its registers standing for shared
    /// variables (`bound`): they are read when the function starts and
    /// written back when it ends, however it ends.
    fn run_frame(
        &mut self,
        func_id: FuncId,
        args: Vec<Value>,
        captures: &[Value],
        bound: Vec<(Reg, SharedVarId)>,
    ) -> Result<(Option<Value>, Value), String> {
        let chunk = self.program.chunks[func_id].clone();
        let cap_offset = chunk.param_count;
        let mut regs = vec![Value::Unit; chunk.num_regs.max(cap_offset + captures.len() + 1)];
        for (i, v) in args.into_iter().take(cap_offset).enumerate() {
            regs[i] = v;
        }
        for (i, c) in captures.iter().enumerate() {
            regs[cap_offset + i] = c.clone();
        }

        let mut shared = FrameSharedVars {
            bound,
            ..FrameSharedVars::default()
        };
        self.read_shared_vars(&shared.bound, &mut regs, [None, None]);
        let result = self.run_code(&chunk, &mut regs, &mut shared);
        if !shared.bound.is_empty() {
            if let Some(except) = shared.reload_except.take() {
                self.read_shared_vars(&shared.bound, &mut regs, except);
            }
            self.write_shared_vars(&shared.bound, &regs);
            let mut store = self.shared_vars.lock().unwrap_or_else(|e| e.into_inner());
            for id in &shared.introduced {
                store.values.remove(id);
            }
        }
        result
    }

    fn read_shared_vars(
        &self,
        bound: &[(Reg, SharedVarId)],
        regs: &mut [Value],
        except: [Option<Reg>; 2],
    ) {
        if bound.is_empty() {
            return;
        }
        let store = self.shared_vars.lock().unwrap_or_else(|e| e.into_inner());
        for (reg, id) in bound {
            if !except.contains(&Some(*reg))
                && let Some(value) = store.values.get(id)
            {
                regs[*reg as usize] = value.clone();
            }
        }
    }

    fn write_shared_vars(&self, bound: &[(Reg, SharedVarId)], regs: &[Value]) {
        let mut store = self.shared_vars.lock().unwrap_or_else(|e| e.into_inner());
        for (reg, id) in bound {
            store.values.insert(*id, regs[*reg as usize].clone());
        }
    }

    fn run_code(
        &mut self,
        chunk: &BytecodeChunk,
        regs: &mut [Value],
        shared: &mut FrameSharedVars,
    ) -> Result<(Option<Value>, Value), String> {
        let mut failed_at = 0usize;
        let result = self.run_code_at(chunk, regs, shared, &mut failed_at);
        if result.is_err() {
            let mut slot = self.error_span.lock().unwrap_or_else(|e| e.into_inner());
            if slot.is_none() {
                *slot = Some(chunk.spans.get(failed_at).copied().flatten());
            }
        }
        result
    }

    fn run_code_at(
        &mut self,
        chunk: &BytecodeChunk,
        regs: &mut [Value],
        shared: &mut FrameSharedVars,
        failed_at: &mut usize,
    ) -> Result<(Option<Value>, Value), String> {
        let mock_depth_on_entry = self.mock_stack.len();
        let mut ip = 0usize;

        while ip < chunk.code.len() {
            let instr = &chunk.code[ip];
            *failed_at = ip;
            ip += 1;

            if !shared.bound.is_empty() {
                if let Some(except) = shared.reload_except.take() {
                    self.read_shared_vars(&shared.bound, regs, except);
                }
                if let Some(written) = instr.registers_written_by_a_call() {
                    self.write_shared_vars(&shared.bound, regs);
                    shared.reload_except = Some(written);
                }
            }

            match instr {
                Instr::LoadConst { dst, val } => regs[*dst as usize] = val.clone(),
                Instr::Move { dst, src } => regs[*dst as usize] = regs[*src as usize].clone(),
                Instr::TakePlace { dst, root, path } => {
                    let steps = resolve_steps(path, regs);
                    regs[*dst as usize] = if shared.bound.iter().any(|(reg, _)| reg == root) {
                        read_at_path(&regs[*root as usize], &steps)?
                    } else {
                        take_at_path(&mut regs[*root as usize], &steps)?
                    };
                }
                Instr::TakeVar { dst, src } => {
                    // A variable a mock handler shares is read by the handler
                    // during the call, so it keeps its value.
                    regs[*dst as usize] = if shared.bound.iter().any(|(reg, _)| reg == src) {
                        regs[*src as usize].clone()
                    } else {
                        std::mem::replace(&mut regs[*src as usize], Value::Unit)
                    };
                }
                Instr::UnaryNeg { dst, src } => {
                    regs[*dst as usize] = match &regs[*src as usize] {
                        Value::Int(n) => Value::Int(
                            n.checked_neg()
                                .ok_or_else(|| "integer overflow in unary `-`".to_string())?,
                        ),
                        Value::Float(v) => Value::Float(-v),
                        Value::Duration(d) => Value::Duration(
                            d.checked_neg()
                                .ok_or_else(|| "Duration overflow in unary `-`".to_string())?,
                        ),
                        Value::Decimal(d) => Value::Decimal(
                            d.checked_neg()
                                .ok_or_else(|| "Decimal overflow in unary `-`".to_string())?,
                        ),
                        Value::BigInt(n) => Value::BigInt(Arc::new(-n.as_ref())),
                        other => return Err(format!("cannot negate `{other}`")),
                    };
                }
                Instr::UnaryNot { dst, src } => match &regs[*src as usize] {
                    Value::Bool(b) => regs[*dst as usize] = Value::Bool(!b),
                    Value::Int(n) => regs[*dst as usize] = Value::Int(!n),
                    other => return Err(format!("expected Bool in `!`, got `{other}`")),
                },
                Instr::Binary { dst, op, lhs, rhs } => {
                    regs[*dst as usize] =
                        eval_binary(*op, &regs[*lhs as usize], &regs[*rhs as usize])?;
                }
                Instr::Concat { dst, srcs } => {
                    let mut out = String::new();
                    for &r in srcs {
                        out.push_str(&regs[r as usize].to_string());
                    }
                    regs[*dst as usize] = Value::String(Arc::new(out));
                }
                Instr::AppendText { dst, srcs } => {
                    let mut tail = String::new();
                    for &r in srcs {
                        tail.push_str(&regs[r as usize].to_string());
                    }
                    match &mut regs[*dst as usize] {
                        Value::String(text) => Arc::make_mut(text).push_str(&tail),
                        other => {
                            let joined = format!("{other}{tail}");
                            *other = Value::String(Arc::new(joined));
                        }
                    }
                }
                Instr::MakeTuple { dst, elems } => {
                    let vs = elems.iter().map(|&r| regs[r as usize].clone()).collect();
                    regs[*dst as usize] = Value::Tuple(Arc::new(vs));
                }
                Instr::MakeList { dst, elems } => {
                    let vs = elems.iter().map(|&r| regs[r as usize].clone()).collect();
                    regs[*dst as usize] = Value::List(Arc::new(vs));
                }
                Instr::MakeRange { dst, start, end } => {
                    let (Value::Int(start), Value::Int(end)) =
                        (&regs[*start as usize], &regs[*end as usize])
                    else {
                        return Err("expected Int range bounds".into());
                    };
                    let (start, end) = (*start, *end);
                    let len = (end as i128 - start as i128).max(0);
                    if len > MAX_RANGE_LIST_LEN as i128 {
                        return Err(format!(
                            "range `{start}..{end}` has {len} elements; as a list it may have at most {MAX_RANGE_LIST_LEN} (a `for` loop over a range builds no list)"
                        ));
                    }
                    regs[*dst as usize] =
                        Value::List(Arc::new((start..end).map(Value::Int).collect()));
                }
                Instr::ListPush { list_reg, val_reg } => {
                    let val = regs[*val_reg as usize].clone();
                    if let Value::List(arc_vec) = &mut regs[*list_reg as usize] {
                        Arc::make_mut(arc_vec).push(val);
                    }
                }
                Instr::ListLen { dst, list_reg } => {
                    let len = match &regs[*list_reg as usize] {
                        Value::List(vs) => vs.len() as i64,
                        Value::Map(kvs) => kvs.len() as i64,
                        _ => 0,
                    };
                    regs[*dst as usize] = Value::Int(len);
                }
                Instr::ListGetRaw {
                    dst,
                    list_reg,
                    idx_reg,
                } => {
                    let Value::Int(i) = regs[*idx_reg as usize] else {
                        return Err("expected Int loop index".into());
                    };
                    regs[*dst as usize] = match &regs[*list_reg as usize] {
                        Value::List(vs) => vs[i as usize].clone(),
                        Value::Map(kvs) => {
                            let (k, v) = kvs
                                .get_index(i as usize)
                                .ok_or("map loop index out of range")?;
                            Value::Tuple(Arc::new(vec![k.clone(), v.clone()]))
                        }
                        _ => Value::Unit,
                    };
                }
                Instr::MakeMap { dst, entries } => {
                    let mut map_vec = MapEntries::with_capacity(entries.len());
                    for &(kr, vr) in entries {
                        map_vec.insert(regs[kr as usize].clone(), regs[vr as usize].clone());
                    }
                    regs[*dst as usize] = Value::Map(Arc::new(map_vec));
                }
                Instr::MakeStruct { dst, name, fields } => {
                    let fs: Vec<(String, Value)> = fields
                        .iter()
                        .map(|(k, r)| (k.clone(), regs[*r as usize].clone()))
                        .collect();
                    check_response_status(name, &fs)?;
                    regs[*dst as usize] = Value::Struct(Arc::new(StructVal {
                        name: name.clone(),
                        fields: fs,
                    }));
                }
                Instr::MakeEnum {
                    dst,
                    enum_name,
                    variant,
                    kind,
                } => {
                    let data = match kind {
                        CompiledEnumPayload::Unit => EnumData::Unit,
                        CompiledEnumPayload::Tuple(rs) => {
                            EnumData::Tuple(rs.iter().map(|&r| regs[r as usize].clone()).collect())
                        }
                        CompiledEnumPayload::Struct(fs) => EnumData::Struct(
                            fs.iter()
                                .map(|(k, r)| (k.clone(), regs[*r as usize].clone()))
                                .collect(),
                        ),
                    };
                    regs[*dst as usize] = Value::Enum(Arc::new(EnumVal {
                        enum_name: enum_name.clone(),
                        variant: variant.clone(),
                        data,
                    }));
                }
                Instr::MakeOption { dst, inner } => {
                    regs[*dst as usize] =
                        Value::Option(inner.map(|r| Box::new(regs[r as usize].clone())));
                }
                Instr::MakeResult { dst, is_ok, val } => {
                    regs[*dst as usize] = Value::Result {
                        is_ok: *is_ok,
                        val: Box::new(regs[*val as usize].clone()),
                    };
                }
                Instr::MakeHtml {
                    dst,
                    tag,
                    attrs,
                    children,
                } => {
                    let mut r_attrs = Vec::new();
                    for (k, r, checked_url) in attrs {
                        let url_safe = |text: String| {
                            if *checked_url { safe_url(text) } else { text }
                        };
                        match &regs[*r as usize] {
                            Value::Bool(false) | Value::Option(None) => {}
                            Value::Bool(true) => r_attrs.push((k.clone(), String::new())),
                            Value::Option(Some(inner)) => {
                                r_attrs.push((k.clone(), url_safe(inner.to_string())))
                            }
                            other => r_attrs.push((k.clone(), url_safe(other.to_string()))),
                        }
                    }
                    let mut r_children = Vec::new();
                    for ch in children {
                        match ch {
                            CompiledHtmlChild::Text(s) => {
                                r_children.push(HtmlNode::EscapedText(s.clone()));
                            }
                            CompiledHtmlChild::Expr(r) => {
                                push_html_value(&regs[*r as usize], &mut r_children);
                            }
                        }
                    }
                    regs[*dst as usize] = Value::Html(Arc::new(HtmlNode::Element {
                        tag: tag.clone(),
                        attrs: r_attrs,
                        children: r_children,
                    }));
                }
                Instr::MakeClosure {
                    dst,
                    func_id,
                    captures,
                } => {
                    let caps = captures.iter().map(|&r| regs[r as usize].clone()).collect();
                    regs[*dst as usize] = Value::Closure(Arc::new(ClosureVal {
                        func_id: *func_id,
                        captures: caps,
                    }));
                }
                Instr::GetField { dst, base, field } => {
                    regs[*dst as usize] = match &regs[*base as usize] {
                        Value::Struct(s) => match s.fields.iter().find(|(k, _)| k == field) {
                            Some((_, Value::Lazy(lazy))) => lazy.settle()?,
                            Some((_, value)) => value.clone(),
                            None => {
                                return Err(format!(
                                    "missing field `{field}` on `{}`",
                                    display_name(&s.name)
                                ));
                            }
                        },
                        other => return Err(format!("cannot read field `{field}` on `{other}`")),
                    };
                }
                Instr::SetField { obj_reg, path, val } => {
                    // The value register holds the value for this write alone.
                    let new_val = std::mem::replace(&mut regs[*val as usize], Value::Unit);
                    let resolved_steps: Vec<ResolvedStep> = path
                        .iter()
                        .map(|s| match s {
                            LValueStep::Field(f) => ResolvedStep::Field(f.clone()),
                            LValueStep::Index(ir) => {
                                ResolvedStep::Index(regs[*ir as usize].clone())
                            }
                        })
                        .collect();
                    mutate_cow_path(&mut regs[*obj_reg as usize], &resolved_steps, new_val)?;
                    if let Value::Struct(changed) = &regs[*obj_reg as usize] {
                        check_response_status(&changed.name, &changed.fields)?;
                    }
                }
                Instr::Index { dst, base, index } => {
                    let idx_val = &regs[*index as usize];
                    regs[*dst as usize] = match &regs[*base as usize] {
                        Value::List(items) => {
                            if let Value::Int(i) = idx_val {
                                if *i >= 0 && (*i as usize) < items.len() {
                                    Value::Option(Some(Box::new(items[*i as usize].clone())))
                                } else {
                                    Value::Option(None)
                                }
                            } else {
                                Value::Option(None)
                            }
                        }
                        Value::Map(entries) => {
                            Value::Option(entries.get(idx_val).map(|v| Box::new(v.clone())))
                        }
                        other => return Err(format!("cannot index into `{other}`")),
                    };
                }
                Instr::IndexExisting { dst, base, index } => {
                    let idx_val = &regs[*index as usize];
                    regs[*dst as usize] = match &regs[*base as usize] {
                        Value::List(items) => match idx_val {
                            Value::Int(i) if *i >= 0 && (*i as usize) < items.len() => {
                                items[*i as usize].clone()
                            }
                            other => {
                                return Err(format!(
                                    "index {other} is out of bounds for a list of length {}",
                                    items.len()
                                ));
                            }
                        },
                        Value::Map(entries) => entries.get(idx_val).cloned().ok_or_else(|| {
                            format!("key {} is not in the map", idx_val.debug_str())
                        })?,
                        other => return Err(format!("cannot index into `{other}`")),
                    };
                }
                Instr::Jump { target } => ip = *target,
                Instr::Cover { point } => {
                    self.program.cover_hits[*point].store(true, Ordering::Relaxed);
                }
                Instr::JumpIfFalse { cond, target } => {
                    if regs[*cond as usize] == Value::Bool(false) {
                        ip = *target;
                    }
                }
                Instr::TryMatch {
                    scrut,
                    pattern,
                    bind_regs,
                    fail_target,
                } => {
                    let mut extracted = Vec::with_capacity(bind_regs.len());
                    if match_pattern(&regs[*scrut as usize], pattern, &mut extracted) {
                        for (&r, v) in bind_regs.iter().zip(extracted) {
                            regs[r as usize] = v;
                        }
                    } else {
                        ip = *fail_target;
                    }
                }
                Instr::TryUnwrap { dst, src, in_test } => match regs[*src as usize].clone() {
                    Value::Result { is_ok: true, val } | Value::Option(Some(val)) => {
                        regs[*dst as usize] = *val;
                    }
                    Value::Result { is_ok: false, val } => {
                        if *in_test {
                            self.mock_stack.truncate(mock_depth_on_entry);
                            return Err(format!("`?` in test received `Err({})`", val.debug_str()));
                        }
                        self.mock_stack.truncate(mock_depth_on_entry);
                        let self_out = chunk.mutates_self.then(|| regs[0].clone());
                        return Ok((self_out, Value::Result { is_ok: false, val }));
                    }
                    Value::Option(None) => {
                        if *in_test {
                            self.mock_stack.truncate(mock_depth_on_entry);
                            return Err("`?` in test received `None`".into());
                        }
                        self.mock_stack.truncate(mock_depth_on_entry);
                        let self_out = chunk.mutates_self.then(|| regs[0].clone());
                        return Ok((self_out, Value::Option(None)));
                    }
                    other => return Err(format!("`?` applied to `{other}`")),
                },
                Instr::CallFn { dst, func_id, args } => {
                    let call_args = take_arguments(regs, args);
                    regs[*dst as usize] = self.call_func(*func_id, &call_args, &[])?;
                }
                Instr::CallValue { dst, callee, args } => {
                    let Value::Closure(cl) = regs[*callee as usize].clone() else {
                        return Err("attempted to call non-closure value".into());
                    };
                    let call_args = take_arguments(regs, args);
                    regs[*dst as usize] = self.call_func(cl.func_id, &call_args, &cl.captures)?;
                }
                Instr::CallBuiltin {
                    dst,
                    group,
                    method,
                    type_arg,
                    args,
                    ..
                } => {
                    let call_args: Vec<Value> =
                        args.iter().map(|&r| regs[r as usize].clone()).collect();
                    regs[*dst as usize] =
                        self.exec_builtin(group, method, type_arg.as_ref(), &call_args)?;
                }
                Instr::CallMethodByName {
                    dst,
                    method,
                    receiver,
                    args,
                    writeback_reg,
                    in_place,
                } => {
                    let call_args: Vec<Value> =
                        args.iter().map(|&r| regs[r as usize].clone()).collect();
                    // A method that changes a list or a map works on the value
                    // taken out of its place: with the place still holding it,
                    // every change would copy the whole value.
                    if *in_place && let Some((root_reg, steps)) = writeback_reg {
                        let resolved_steps = resolve_steps(steps, regs);
                        let mut place_val =
                            take_at_path(&mut regs[*root_reg as usize], &resolved_steps)?;
                        let outcome = self.exec_method_by_name(&mut place_val, method, &call_args);
                        mutate_cow_path(&mut regs[*root_reg as usize], &resolved_steps, place_val)?;
                        regs[*dst as usize] = outcome?.1;
                        continue;
                    }
                    // The receiver register belongs to this call alone, so the
                    // value is taken out of it: a copy left behind would make
                    // the next change of the same text or list copy it whole.
                    let mut recv_val =
                        std::mem::replace(&mut regs[*receiver as usize], Value::Unit);
                    let (mutated_recv, ret) =
                        self.exec_method_by_name(&mut recv_val, method, &call_args)?;
                    regs[*dst as usize] = ret;
                    if mutated_recv && let Some((root_reg, steps)) = writeback_reg {
                        if steps.is_empty() {
                            regs[*root_reg as usize] = recv_val;
                        } else {
                            let resolved_steps: Vec<ResolvedStep> = steps
                                .iter()
                                .map(|s| match s {
                                    LValueStep::Field(f) => ResolvedStep::Field(f.clone()),
                                    LValueStep::Index(ir) => {
                                        ResolvedStep::Index(regs[*ir as usize].clone())
                                    }
                                })
                                .collect();
                            mutate_cow_path(
                                &mut regs[*root_reg as usize],
                                &resolved_steps,
                                recv_val,
                            )?;
                        }
                    }
                }
                Instr::CallCapability {
                    dst,
                    cap,
                    method,
                    type_arg,
                    ret_ty,
                    args,
                } => {
                    let call_args: Vec<Value> =
                        args.iter().map(|&r| regs[r as usize].clone()).collect();
                    regs[*dst as usize] = self.dispatch_capability(
                        cap,
                        method,
                        type_arg.as_ref(),
                        ret_ty.as_ref(),
                        &call_args,
                    )?;
                }
                Instr::PushMock {
                    capability,
                    handlers,
                    capture_sources,
                    shared: shared_regs,
                } => {
                    for reg in shared_regs {
                        if shared.bound.iter().any(|(bound, _)| bound == reg) {
                            continue;
                        }
                        let mut store = self.shared_vars.lock().unwrap_or_else(|e| e.into_inner());
                        let id = store.next_id;
                        store.next_id += 1;
                        store.values.insert(id, regs[*reg as usize].clone());
                        shared.bound.push((*reg, id));
                        shared.introduced.push(id);
                    }
                    let mut map = HashMap::new();
                    for ((m_name, r), sources) in handlers.iter().zip(capture_sources) {
                        let handler_shared = sources
                            .iter()
                            .enumerate()
                            .filter_map(|(capture, source)| {
                                let source = (*source)?;
                                shared
                                    .bound
                                    .iter()
                                    .find(|(reg, _)| *reg == source)
                                    .map(|(_, id)| (capture, *id))
                            })
                            .collect();
                        map.insert(
                            m_name.clone(),
                            MockHandler {
                                closure: regs[*r as usize].clone(),
                                shared: handler_shared,
                            },
                        );
                    }
                    self.mock_stack.push((capability.clone(), map));
                }
                Instr::PopMock => {
                    self.mock_stack.pop();
                }
                Instr::Return { src } => {
                    self.mock_stack.truncate(mock_depth_on_entry);
                    let self_out = chunk.mutates_self.then(|| regs[0].clone());
                    return Ok((self_out, regs[*src as usize].clone()));
                }
            }
        }

        self.mock_stack.truncate(mock_depth_on_entry);
        let self_out = chunk.mutates_self.then(|| regs[0].clone());
        Ok((self_out, Value::Unit))
    }

    fn dispatch_capability(
        &mut self,
        cap: &str,
        method: &str,
        type_arg: Option<&Ty>,
        ret_ty: Option<&Ty>,
        args: &[Value],
    ) -> Result<Value, String> {
        if self.past_deadline() {
            return Err(format!("{TIMED_OUT}; `{cap}.{method}` was not called"));
        }
        let takes_lazy = self
            .lazy_takers
            .iter()
            .any(|(taker, name)| taker == cap && name == method);
        let settled = if takes_lazy {
            None
        } else {
            lazy::settle_args(args)?
        };
        let args = settled.as_deref().unwrap_or(args);
        if cap == "Sql"
            && method == "transaction"
            && let [Value::Closure(body)] = args
        {
            return self.run_transaction(cap, body);
        }
        if cap == "Net"
            && matches!(method, "serve_tcp" | "serve_udp")
            && !self.mock_stack.iter().any(|(mock_cap, _)| mock_cap == cap)
            && let [endpoint, Value::Closure(handle), Value::Int(limit)] = args
        {
            return self.run_server(method, endpoint, handle, *limit);
        }
        if cap == "Http"
            && method == "serve"
            && !self.mock_stack.iter().any(|(mock_cap, _)| mock_cap == cap)
            && let [Value::Closure(handle), server] = args
        {
            return self.run_http_server(handle, server);
        }
        if cap == "State"
            && !self.mock_stack.iter().any(|(mock_cap, _)| mock_cap == cap)
            && let Some(answer) = self.run_state(method, ret_ty, args)?
        {
            return Ok(answer);
        }
        let mut mocked = false;
        for (mock_cap, handlers) in self.mock_stack.iter().rev() {
            if mock_cap == cap {
                mocked = true;
                if let Some(MockHandler {
                    closure: Value::Closure(cl),
                    shared,
                }) = handlers.get(method).cloned()
                {
                    let answer = self.call_mock_handler(&cl, args, &shared)?;
                    // The arm is checked against the method as declared, where
                    // `T` can be anything; the call knows what `T` is.
                    if let Some(expected) = ret_ty
                        && !value_has_type(&answer, expected)
                    {
                        return Err(format!(
                            "the `mock {cap}` arm `{method}` answered `{}`, but this call expects `{}`; answer with a value of that type",
                            answer.debug_str(),
                            display_name(&expected.display())
                        ));
                    }
                    return Ok(answer);
                }
            }
        }
        // Inside a `mock` of the capability nothing real runs: a method the
        // mock leaves out would otherwise write files or touch the database
        // in the middle of a test.
        if mocked {
            return Err(format!(
                "`{cap}.{method}` is not mocked in this `mock {cap}`; add an arm `{method}(...) => ...` to it"
            ));
        }
        if let Some(host_fn) = self.host_caps.get(cap).cloned() {
            if let Some(ty) = type_arg {
                self.compute_field_defaults(ty)?;
            }
            let ctx = CapabilityCallCtx {
                cap,
                method,
                type_arg,
                program: &self.program,
                field_defaults: &self.field_defaults,
                transaction: self.transaction,
            };
            return host_fn(&ctx, args);
        }
        Err(format!(
            "capability `{cap}.{method}` called without an active `mock {cap}` or host provider"
        ))
    }

    /// `Http.serve`: the host runs the server, and every request runs
    /// `handle` in a VM of its own made from this one. A server cannot
    /// start inside a request, where it would hold the request forever.
    fn run_http_server(&mut self, handle: &ClosureVal, server: &Value) -> Result<Value, String> {
        if self.in_http_handler {
            return Err(
                "`Http.serve` is called while a request of `Http.serve` is answered; start every server from `main`, next to each other with `concurrent`".to_string(),
            );
        }
        let Some(host) = self.http_server.clone() else {
            return Err(
                "capability `Http.serve` called without an active `mock Http` or host provider"
                    .to_string(),
            );
        };
        let template = Mutex::new(self.task_vm());
        let make_vm: RequestVmFactory = Arc::new(move || {
            template
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .request_vm()
        });
        host(HttpServeCall {
            server: server.clone(),
            handler: ClosureVal::clone(handle),
            make_vm,
        })
    }

    /// `Net.serve_tcp` and `Net.serve_udp`: `limit` tasks, each a VM as
    /// `concurrent_each` gives, take what the leaf accepts on `endpoint`
    /// (`Net.accept` for a connection, `Net.receive` for a datagram), run
    /// `handle` on it and give the leaf the outcome (`Net.handled`), which
    /// closes the connection or sends the answer and logs what failed. A
    /// failing `handle` does not stop the server; it returns once the leaf
    /// answers that it stopped, on Ctrl-C or SIGTERM or a closed endpoint,
    /// and tells the leaf (`Net.stop_serving`), which ends the program on a
    /// signal while no server runs.
    fn run_server(
        &mut self,
        method: &str,
        endpoint: &Value,
        handle: &ClosureVal,
        limit: i64,
    ) -> Result<Value, String> {
        let Some(host) = self.host_caps.get("Net").cloned() else {
            return Err(format!(
                "capability `Net.{method}` called without an active `mock Net` or host provider"
            ));
        };
        let step = |vm: &Vm, step: &str, step_args: &[Value]| {
            let ctx = CapabilityCallCtx {
                cap: "Net",
                method: step,
                type_arg: None,
                program: &vm.program,
                field_defaults: &vm.field_defaults,
                transaction: vm.transaction,
            };
            host(&ctx, step_args)
        };
        let started = step(self, "start_serving", std::slice::from_ref(endpoint))?;
        if !matches!(started, Value::Result { is_ok: true, .. }) {
            return Ok(started);
        }
        let take = if method == "serve_tcp" {
            "accept"
        } else {
            "receive"
        };
        let limit = usize::try_from(limit).unwrap_or(1).max(1);
        let failed: Mutex<Option<String>> = Mutex::new(None);
        std::thread::scope(|s| {
            let workers: Vec<_> = (0..limit)
                .map_while(|_| {
                    let mut sub_vm = self.task_vm();
                    let (failed, step) = (&failed, &step);
                    let spawned = std::thread::Builder::new()
                        .stack_size(VM_STACK_SIZE)
                        .spawn_scoped(s, move || {
                            ON_VM_STACK.set(true);
                            loop {
                                if failed.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                                    break;
                                }
                                if sub_vm.past_deadline() {
                                    *failed.lock().unwrap_or_else(|e| e.into_inner()) =
                                        Some(format!("{TIMED_OUT}; `Net.{method}` stopped"));
                                    break;
                                }
                                let item = match step(&sub_vm, take, std::slice::from_ref(endpoint))
                                {
                                    Ok(Value::Option(Some(item))) => *item,
                                    Ok(Value::Option(None)) => continue,
                                    Ok(_) => break,
                                    Err(error) => {
                                        *failed.lock().unwrap_or_else(|e| e.into_inner()) =
                                            Some(error);
                                        break;
                                    }
                                };
                                let outcome = sub_vm.call_func(
                                    handle.func_id,
                                    std::slice::from_ref(&item),
                                    &handle.captures,
                                );
                                let (answer, runtime_error) = match outcome {
                                    Ok(answer) => (answer, String::new()),
                                    Err(error) => (Value::Unit, error),
                                };
                                let handled = step(
                                    &sub_vm,
                                    "handled",
                                    &[
                                        endpoint.clone(),
                                        item,
                                        answer,
                                        Value::String(Arc::new(runtime_error)),
                                    ],
                                );
                                if let Err(error) = handled {
                                    *failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
                                    break;
                                }
                            }
                        })
                        ;
                    match spawned {
                        Ok(worker) => Some(worker),
                        Err(error) => {
                            *failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!(
                                "`Net.{method}` cannot start a task for every one of its {limit} at once ({error}); give a smaller limit"
                            ));
                            None
                        }
                    }
                })
                .collect();
            for worker in workers {
                if worker.join().is_err() {
                    *failed.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(format!("a task of `Net.{method}` panicked"));
                }
            }
        });
        step(self, "stop_serving", &[])?;
        match failed.into_inner().unwrap_or_else(|e| e.into_inner()) {
            Some(error) => Err(error),
            None => Ok(Value::Result {
                is_ok: true,
                val: Box::new(Value::Unit),
            }),
        }
    }

    /// The parts of `State` that run here, not in the leaf: `update` and
    /// `get_or_init` run their function while the leaf keeps the name
    /// claimed, so no other request or task changes it in between. `None`
    /// passes the call on to the leaf as it is.
    fn run_state(
        &mut self,
        method: &str,
        ret_ty: Option<&Ty>,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        let Some(Value::String(name)) = args.first() else {
            return Ok(None);
        };
        let name = name.as_str().to_string();
        if matches!(method, "update" | "get_or_init")
            && let Some(claimed) = &self.state_claimed
        {
            return Err(format!(
                "`State.{method}(\"{name}\")` runs inside the function of `State` for `\"{claimed}\"`; read with `State.get` there, or change the two names one after the other"
            ));
        }
        if method == "set" && self.state_claimed.as_deref() == Some(name.as_str()) {
            return Err(format!(
                "`State.set(\"{name}\")` runs inside the function that changes `\"{name}\"`; return the new value from that function instead"
            ));
        }
        let Some(host) = self.host_caps.get("State").cloned() else {
            return Ok(None);
        };
        let step = |vm: &Vm, step: &str, step_args: &[Value]| {
            let ctx = CapabilityCallCtx {
                cap: "State",
                method: step,
                type_arg: None,
                program: &vm.program,
                field_defaults: &vm.field_defaults,
                transaction: vm.transaction,
            };
            host(&ctx, step_args)
        };
        let name_value = Value::String(Arc::new(name.clone()));
        let check = |value: &Value, ret_ty: Option<&Ty>| -> Result<(), String> {
            match ret_ty {
                Some(expected) if !value_has_type(value, expected) => Err(format!(
                    "`State` holds `{}` under `\"{name}\"`, but this call expects `{}`; use one type for each name",
                    value.debug_str(),
                    display_name(&expected.display())
                )),
                _ => Ok(()),
            }
        };
        match (method, args) {
            ("get", _) => {
                let answer = step(self, "get", &[name_value])?;
                if let (Value::Option(Some(value)), Some(Ty::Option(inner))) = (&answer, ret_ty) {
                    check(value, Some(inner))?;
                }
                Ok(Some(answer))
            }
            ("update", [_, _, Value::Closure(change)])
            | ("get_or_init", [_, Value::Closure(change)]) => {
                let held = step(self, "claim", std::slice::from_ref(&name_value))?;
                let release = |vm: &Vm, value: Option<Value>| {
                    step(
                        vm,
                        "release",
                        &[name_value.clone(), Value::Option(value.map(Box::new))],
                    )
                };
                let current = match held {
                    Value::Option(current) => current.map(|value| *value),
                    _ => None,
                };
                if let Some(value) = &current
                    && let Err(error) = check(value, ret_ty)
                {
                    release(self, None)?;
                    return Err(error);
                }
                let outcome = match (method, current) {
                    ("get_or_init", Some(value)) => {
                        release(self, None)?;
                        return Ok(Some(value));
                    }
                    ("get_or_init", None) => self.with_state_claimed(&name, |vm| {
                        vm.call_func(change.func_id, &[], &change.captures)
                    }),
                    (_, current) => {
                        let old = current.unwrap_or_else(|| args[1].clone());
                        self.with_state_claimed(&name, |vm| {
                            vm.call_func(change.func_id, &[old], &change.captures)
                        })
                    }
                };
                match outcome {
                    Ok(new) => {
                        release(self, Some(new.clone()))?;
                        Ok(Some(new))
                    }
                    Err(error) => {
                        let _ = release(self, None);
                        Err(error)
                    }
                }
            }
            _ => Ok(None),
        }
    }

    fn with_state_claimed(
        &mut self,
        name: &str,
        run: impl FnOnce(&mut Vm) -> Result<Value, String>,
    ) -> Result<Value, String> {
        self.state_claimed = Some(name.to_string());
        let outcome = run(self);
        self.state_claimed = None;
        outcome
    }

    /// `cap.transaction(body)`: the leaf begins a transaction, the body runs
    /// here with the mocks and variables of the caller, and the leaf commits
    /// it when the body returns `Ok` and rolls it back otherwise. Inside a
    /// `mock` of the capability only the body runs: a transaction is
    /// structure, the methods the body calls are the effects.
    fn run_transaction(&mut self, cap: &str, body: &ClosureVal) -> Result<Value, String> {
        if self.transaction.is_some() {
            return Ok(error_result(format!(
                "`{cap}.transaction` is already open; call the inner work directly"
            )));
        }
        let mocked = self.mock_stack.iter().any(|(mock_cap, _)| mock_cap == cap);
        let host = if mocked {
            None
        } else {
            let Some(host) = self.host_caps.get(cap).cloned() else {
                return Err(format!(
                    "capability `{cap}.transaction` called without an active `mock {cap}` or host provider"
                ));
            };
            Some(host)
        };
        let open = match host {
            Some(host) => {
                let open = OpenTransaction {
                    cap: cap.to_string(),
                    id: NEXT_TRANSACTION.fetch_add(1, Ordering::Relaxed),
                    host,
                    program: Arc::clone(&self.program),
                    ended: false,
                };
                let began = open.step("transaction.begin")?;
                if !matches!(began, Value::Result { is_ok: true, .. }) {
                    open.end_without_a_step();
                    return Ok(began);
                }
                Some(open)
            }
            None => None,
        };
        self.transaction = Some(open.as_ref().map_or_else(
            || NEXT_TRANSACTION.fetch_add(1, Ordering::Relaxed),
            |open| open.id,
        ));
        let outcome = self.call_func(body.func_id, &[], &body.captures);
        self.transaction = None;
        let Some(open) = open else {
            return outcome;
        };
        match outcome {
            Ok(Value::Result { is_ok: true, .. }) if self.past_deadline() => {
                let _ = open.end("transaction.rollback");
                Err(TIMED_OUT.to_string())
            }
            Ok(answer @ Value::Result { is_ok: true, .. }) => {
                let committed = open.end("transaction.commit")?;
                if matches!(committed, Value::Result { is_ok: true, .. }) {
                    Ok(answer)
                } else {
                    Ok(committed)
                }
            }
            Ok(answer @ Value::Result { .. }) => {
                open.end("transaction.rollback")?;
                Ok(answer)
            }
            Ok(other) => {
                open.end("transaction.rollback")?;
                Err(format!(
                    "the body of `{cap}.transaction` answered `{}`, not a `Result`",
                    other.debug_str()
                ))
            }
            Err(error) => {
                let _ = open.end("transaction.rollback");
                Err(error)
            }
        }
    }

    /// Computes the defaults of the fields of every struct and struct
    /// variant that a value of `ty` can contain, once per VM.
    fn compute_field_defaults(&mut self, ty: &Ty) -> Result<(), String> {
        let mut pending = vec![ty.clone()];
        let mut seen: HashSet<String> = HashSet::new();
        while let Some(ty) = pending.pop() {
            match ty {
                Ty::List(inner) | Ty::Option(inner) => pending.push(*inner),
                Ty::Map(key, value) | Ty::Result(key, value) => {
                    pending.push(*key);
                    pending.push(*value);
                }
                Ty::Tuple(parts) => pending.extend(parts),
                Ty::Struct { name, args } => {
                    pending.extend(args);
                    if !seen.insert(name.clone()) {
                        continue;
                    }
                    let program = Arc::clone(&self.program);
                    let Some(def) = program.structs.get(&name) else {
                        continue;
                    };
                    for field in &def.fields {
                        pending.push(field.ty.clone());
                        if let Some(func) = field.default_fn {
                            self.compute_field_default(&name, field.name.clone(), func)?;
                        }
                    }
                }
                Ty::Enum { name, args } => {
                    pending.extend(args);
                    if !seen.insert(name.clone()) {
                        continue;
                    }
                    let program = Arc::clone(&self.program);
                    let Some(def) = program.enums.get(&name) else {
                        continue;
                    };
                    for info in def.variants.values() {
                        match info {
                            rsc_ir::VariantInfo::Unit => {}
                            rsc_ir::VariantInfo::Tuple(parts) => {
                                pending.extend(parts.iter().cloned());
                            }
                            rsc_ir::VariantInfo::Struct(fields) => {
                                pending.extend(fields.iter().map(|field| field.ty.clone()));
                            }
                        }
                    }
                    for ((variant, field), func) in &def.default_fns {
                        self.compute_field_default(&name, format!("{variant}.{field}"), *func)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn compute_field_default(
        &mut self,
        owner: &str,
        field: String,
        func: FuncId,
    ) -> Result<(), String> {
        let key = (owner.to_string(), field);
        if !self.field_defaults.contains_key(&key) {
            let value = self.call_func(func, &[], &[])?;
            self.field_defaults.insert(key, value);
        }
        Ok(())
    }

    fn call_mock_handler(
        &mut self,
        handler: &ClosureVal,
        args: &[Value],
        shared: &[(usize, SharedVarId)],
    ) -> Result<Value, String> {
        if shared.is_empty() {
            return self.call_func(handler.func_id, args, &handler.captures);
        }
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(call_depth_error(&self.program.chunks[handler.func_id].name));
        }
        let first_capture = self.program.chunks[handler.func_id].param_count;
        let bound = shared
            .iter()
            .map(|(capture, id)| ((first_capture + capture) as Reg, *id))
            .collect();

        let lock = self.shared_handler_lock.clone();
        let guard = (!self.in_shared_handler)
            .then(|| lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        let was_in_shared_handler = std::mem::replace(&mut self.in_shared_handler, true);
        self.call_depth += 1;
        let result = self.run_frame(handler.func_id, args.to_vec(), &handler.captures, bound);
        self.call_depth -= 1;
        self.in_shared_handler = was_in_shared_handler;
        drop(guard);
        result.map(|(_, value)| value)
    }

    fn exec_builtin(
        &mut self,
        group: &str,
        method: &str,
        type_arg: Option<&Ty>,
        args: &[Value],
    ) -> Result<Value, String> {
        match (group, method) {
            ("Core", "print" | "println") => {
                let text: Vec<_> = args.iter().map(|v| v.to_string()).collect();
                let line = text.join(" ");
                println!("{line}");
                self.stdout.push(line);
                Ok(Value::Unit)
            }
            ("Core", "assert") => {
                if args.first() == Some(&Value::Bool(true)) {
                    Ok(Value::Unit)
                } else {
                    Err(rsc_diagnostics::ASSERT_FAILED.into())
                }
            }
            ("Core", "fuzz") => {
                let (Some(Value::List(seeds)), Some(Value::Closure(check))) =
                    (args.first(), args.get(1))
                else {
                    return Err("fuzz expects a list of seeds and a function".into());
                };
                let (seeds, check) = (seeds.clone(), check.clone());
                self.run_fuzz(&seeds, &check, matches!(type_arg, Some(Ty::String)))
            }
            ("Core", "skip") => Err(rsc_diagnostics::test_skipped(
                &args
                    .first()
                    .map(|reason| reason.to_string())
                    .unwrap_or_default(),
            )),
            ("Core", "requires_failed") => Err(args
                .first()
                .map(|message| message.to_string())
                .unwrap_or_default()),
            ("Core", "assert_eq") => {
                if args.len() == 2 && args[0] == args[1] {
                    Ok(Value::Unit)
                } else {
                    Err(format!(
                        "assertion failed: left != right\n  left:  {}\n  right: {}",
                        args.first().map(|v| v.debug_str()).unwrap_or_default(),
                        args.get(1).map(|v| v.debug_str()).unwrap_or_default(),
                    ))
                }
            }
            ("Core", "concurrent") => {
                // Parallel execution across worker threads sharing `Arc<CompiledProgram>` + host Leafs!
                let closures: Vec<Arc<ClosureVal>> = args
                    .iter()
                    .filter_map(|a| {
                        if let Value::Closure(cl) = a {
                            Some(cl.clone())
                        } else {
                            None
                        }
                    })
                    .collect();

                if closures.len() <= 1 {
                    let mut out = Vec::with_capacity(closures.len());
                    for cl in closures {
                        out.push(self.call_func(cl.func_id, &[], &cl.captures)?);
                    }
                    return Ok(Value::Tuple(Arc::new(out)));
                }

                let results: Vec<Result<Value, String>> = std::thread::scope(|s| {
                    let handles: Vec<_> = closures
                        .into_iter()
                        .map(|cl| {
                            let mut sub_vm = self.task_vm();
                            std::thread::Builder::new()
                                .stack_size(VM_STACK_SIZE)
                                .spawn_scoped(s, move || {
                                    ON_VM_STACK.set(true);
                                    sub_vm.call_func(cl.func_id, &[], &cl.captures)
                                })
                                .expect("failed to spawn a concurrent VM thread")
                        })
                        .collect();
                    handles
                        .into_iter()
                        .map(|h| {
                            h.join()
                                .unwrap_or_else(|_| Err("concurrent task panicked".into()))
                        })
                        .collect()
                });

                let mut out = Vec::with_capacity(results.len());
                for r in results {
                    out.push(r?);
                }
                Ok(Value::Tuple(Arc::new(out)))
            }
            ("Core", "concurrent_each") => {
                let (Some(Value::List(items)), Some(Value::Int(limit)), Some(Value::Closure(work))) =
                    (args.first(), args.get(1), args.get(2))
                else {
                    return Err("concurrent_each expects a list, a limit and a function".into());
                };
                let limit = usize::try_from(*limit)
                    .ok()
                    .filter(|limit| *limit >= 1)
                    .ok_or_else(|| {
                        format!(
                            "`concurrent_each` runs at least one call at a time, found a limit of {limit}; give a limit of 1 or more, such as the number of connections to use"
                        )
                    })?;
                let items = items.clone();
                let work = work.clone();
                let next = std::sync::atomic::AtomicUsize::new(0);
                let failed = std::sync::atomic::AtomicBool::new(false);
                let results: Mutex<Vec<Option<Result<Value, String>>>> =
                    Mutex::new(vec![None; items.len()]);
                std::thread::scope(|s| {
                    let workers: Vec<_> = (0..limit.min(items.len()))
                        .map(|_| {
                            let mut sub_vm = self.task_vm();
                            let (items, work, next, failed, results) =
                                (&items, &work, &next, &failed, &results);
                            std::thread::Builder::new()
                                .stack_size(VM_STACK_SIZE)
                                .spawn_scoped(s, move || {
                                    ON_VM_STACK.set(true);
                                    while !failed.load(Ordering::SeqCst) {
                                        let at = next.fetch_add(1, Ordering::SeqCst);
                                        let Some(item) = items.get(at) else { break };
                                        let result = sub_vm.call_func(
                                            work.func_id,
                                            std::slice::from_ref(item),
                                            &work.captures,
                                        );
                                        if result.is_err() {
                                            failed.store(true, Ordering::SeqCst);
                                        }
                                        results.lock().unwrap_or_else(|e| e.into_inner())[at] =
                                            Some(result);
                                    }
                                })
                                .expect("failed to spawn a concurrent VM thread")
                        })
                        .collect();
                    for worker in workers {
                        if worker.join().is_err() {
                            failed.store(true, Ordering::SeqCst);
                        }
                    }
                });
                let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
                if let Some(error) = results.iter().flatten().find_map(|r| r.as_ref().err()) {
                    return Err(error.clone());
                }
                let out = results
                    .into_iter()
                    .map(|r| r.unwrap_or_else(|| Err("concurrent task panicked".into())))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Value::List(Arc::new(out)))
            }
            ("Tuple", "get") => {
                if let (Some(Value::Tuple(ts)), Some(Value::Int(i))) = (args.first(), args.get(1)) {
                    Ok(ts.get(*i as usize).cloned().unwrap_or(Value::Unit))
                } else {
                    Ok(Value::Unit)
                }
            }
            ("Option", "wrap_non_opt") => match args.first().cloned().unwrap_or(Value::Unit) {
                v @ Value::Option(_) => Ok(v),
                other => Ok(Value::Option(Some(Box::new(other)))),
            },
            ("Int", "parse") => {
                let Value::String(s) = &args[0] else {
                    return Ok(Value::Option(None));
                };
                let base = match args.get(1) {
                    Some(Value::Int(base)) => text::checked_base(*base, "Int.parse")?,
                    _ => 10,
                };
                Ok(Value::Option(
                    text::parse_int(s, base).map(|n| Box::new(Value::Int(n))),
                ))
            }
            ("Bool", "parse") => {
                let Value::String(s) = &args[0] else {
                    return Ok(Value::Option(None));
                };
                let value = match s.as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                };
                Ok(Value::Option(value.map(|b| Box::new(Value::Bool(b)))))
            }
            ("Float", "parse") => {
                let Value::String(s) = &args[0] else {
                    return Ok(Value::Option(None));
                };
                let number = is_plain_number(s).then(|| s.parse::<f64>().ok()).flatten();
                Ok(Value::Option(number.map(|n| Box::new(Value::Float(n)))))
            }
            ("BigInt", "parse") => {
                let Value::String(s) = &args[0] else {
                    return Ok(Value::Option(None));
                };
                let base = match args.get(1) {
                    Some(Value::Int(base)) => text::checked_base(*base, "BigInt.parse")?,
                    _ => 10,
                };
                Ok(Value::Option(
                    big_int::parse(s, base).map(|n| Box::new(Value::BigInt(Arc::new(n)))),
                ))
            }
            ("BigInt", "from_int") => {
                let Value::Int(n) = args[0] else {
                    return Err("BigInt.from_int expects Int".into());
                };
                Ok(Value::BigInt(Arc::new(BigInt::from(n))))
            }
            ("Decimal", "parse") => {
                let Value::String(s) = &args[0] else {
                    return Ok(Value::Option(None));
                };
                Ok(Value::Option(
                    Decimal::parse_text(s).map(|d| Box::new(Value::Decimal(d))),
                ))
            }
            ("Int", "from_decimal") => {
                let Value::Decimal(d) = args[0] else {
                    return Err("Int.from_decimal expects Decimal".into());
                };
                d.trunc_to_int()
                    .map(Value::Int)
                    .ok_or_else(|| format!("`Int.from_decimal`: {d} does not fit into an `Int`"))
            }
            ("Int", "from_float") => {
                let Value::Float(f) = args[0] else {
                    return Err("Int.from_float expects Float".into());
                };
                float_to_int(f.trunc())
                    .map(Value::Int)
                    .ok_or_else(|| format!("`Int.from_float`: {f} does not fit into an `Int`"))
            }
            ("Float", "from_int") => {
                let Value::Int(n) = args[0] else {
                    return Err("Float.from_int expects Int".into());
                };
                Ok(Value::Float(n as f64))
            }
            ("Float", "from_decimal") => {
                let Value::Decimal(d) = args[0] else {
                    return Err("Float.from_decimal expects Decimal".into());
                };
                Ok(Value::Float(d.to_float()))
            }
            ("Decimal", "from_int") => {
                let Value::Int(n) = args[0] else {
                    return Err("Decimal.from_int expects Int".into());
                };
                Ok(Value::Decimal(Decimal::from_int(n)))
            }
            ("String", "from_code_points") => {
                let Value::List(points) = &args[0] else {
                    return Err("String.from_code_points expects List<Int>".into());
                };
                Ok(Value::Option(
                    text::from_code_points(points).map(|s| Box::new(Value::String(Arc::new(s)))),
                ))
            }
            ("Bytes", "from_utf8") => {
                let Value::String(s) = &args[0] else {
                    return Err("Bytes.from_utf8 expects String".into());
                };
                Ok(Value::Bytes(Arc::new(s.as_bytes().to_vec())))
            }
            ("Bytes", "from_int") => {
                let (Value::Int(n), Value::Int(size)) = (&args[0], &args[1]) else {
                    return Err("Bytes.from_int expects (Int, Int)".into());
                };
                let little_endian = matches!(args.get(2), Some(Value::Bool(true)));
                Ok(Value::Bytes(Arc::new(binary::from_int(
                    *n,
                    *size,
                    little_endian,
                )?)))
            }
            ("Bytes", "from_varint") => {
                let Value::Int(n) = args[0] else {
                    return Err("Bytes.from_varint expects Int".into());
                };
                Ok(Value::Bytes(Arc::new(binary::from_uvarint(
                    binary::zigzag(n),
                ))))
            }
            ("Bytes", "from_uvarint") => {
                let Value::Int(n) = args[0] else {
                    return Err("Bytes.from_uvarint expects Int".into());
                };
                let n = u64::try_from(n).map_err(|_| {
                    format!("`Bytes.from_uvarint` writes a number of 0 or more, found {n}; a negative one is `Bytes.from_varint(n)`")
                })?;
                Ok(Value::Bytes(Arc::new(binary::from_uvarint(n))))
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
                let Value::String(s) = &args[0] else {
                    return Err(format!("Bytes.{method} expects String"));
                };
                Ok(Value::Option(
                    encoding::decode(method, s)
                        .map(|bytes| Box::new(Value::Bytes(Arc::new(bytes)))),
                ))
            }
            ("DateTime", "from_unix") => {
                let Value::Int(ts) = args[0] else {
                    return Err("DateTime.from_unix expects Int".into());
                };
                Ok(Value::DateTime(i128::from(ts) * time::NANOS_PER_SECOND))
            }
            ("DateTime", "parse") => parse_date_time(args),
            ("Date", "parse") => parse_date(args),
            ("Date", "from_parts") => {
                let (Some(Value::Int(year)), Some(Value::Int(month)), Some(Value::Int(day))) =
                    (args.first(), args.get(1), args.get(2))
                else {
                    return Err("Date.from_parts expects year, month and day".into());
                };
                Ok(Value::Option(
                    time::date_from_parts(*year, *month, *day).map(|d| Box::new(Value::Date(d))),
                ))
            }
            ("Duration", unit @ ("hours" | "minutes" | "seconds" | "ms" | "micros" | "nanos")) => {
                let Some(Value::Int(count)) = args.first() else {
                    return Err(format!("Duration.{unit} expects Int"));
                };
                count
                    .checked_mul(duration_unit(unit))
                    .map(Value::Duration)
                    .ok_or_else(|| {
                        format!(
                            "`Duration.{unit}({count})` is longer than a Duration holds (about 292 years)"
                        )
                    })
            }
            ("Duration", "parse") => {
                let Some(Value::String(text)) = args.first() else {
                    return Err("Duration.parse expects String".into());
                };
                Ok(Value::Option(
                    time::parse_duration(text).map(|d| Box::new(Value::Duration(d))),
                ))
            }
            ("Zone", "named") => {
                let Some(Value::String(name)) = args.first() else {
                    return Err("Zone.named expects String".into());
                };
                Ok(Value::Option(
                    time::zone_named(name).map(|zone| Box::new(Value::Zone(zone))),
                ))
            }
            ("Zone", "utc") => Ok(Value::Zone(time::utc_zone())),
            ("Json", "encode") => {
                let indent = match args.get(1) {
                    Some(Value::String(indent)) => indent.as_str(),
                    _ => "",
                };
                Ok(Value::String(Arc::new(
                    args[0].to_json_indented(&self.program.enums, indent)?,
                )))
            }
            _ => {
                if let Some(ext) = self.builtin_ext.clone() {
                    if let Some(ty) = type_arg {
                        self.compute_field_defaults(ty)?;
                    }
                    let settled = lazy::settle_args(args)?;
                    let args = settled.as_deref().unwrap_or(args);
                    let ctx = CapabilityCallCtx {
                        cap: group,
                        method,
                        type_arg,
                        program: &self.program,
                        field_defaults: &self.field_defaults,
                        transaction: self.transaction,
                    };
                    return ext(&ctx, args);
                }
                Err(format!("unknown builtin `{group}.{method}`"))
            }
        }
    }

    /// `items` in the order of the comparator `cl` (negative, zero or
    /// positive, as `a - b`): a stable merge sort, so equal elements keep
    /// their order, with `n log n` calls of the comparator.
    fn merge_sort_by(&mut self, cl: &ClosureVal, items: Vec<Value>) -> Result<Vec<Value>, String> {
        let mut current = items;
        let mut width = 1;
        while width < current.len() {
            let mut merged = Vec::with_capacity(current.len());
            let mut rest = current.into_iter().peekable();
            while rest.peek().is_some() {
                let left: Vec<Value> = rest.by_ref().take(width).collect();
                let right: Vec<Value> = rest.by_ref().take(width).collect();
                let mut left = left.into_iter().peekable();
                let mut right = right.into_iter().peekable();
                while let (Some(a), Some(b)) = (left.peek(), right.peek()) {
                    let order =
                        self.call_func(cl.func_id, &[a.clone(), b.clone()], &cl.captures)?;
                    let Value::Int(order) = order else {
                        return Err("List.sort_by comparator must return Int".into());
                    };
                    let next = if order > 0 { right.next() } else { left.next() };
                    merged.extend(next);
                }
                merged.extend(left);
                merged.extend(right);
            }
            current = merged;
            width *= 2;
        }
        Ok(current)
    }

    /// The key `key` gives an element of a heap.
    fn heap_key(&mut self, key: &ClosureVal, item: &Value) -> Result<Value, String> {
        self.call_func(key.func_id, std::slice::from_ref(item), &key.captures)
    }

    /// The last element of `heap` moved up to its place: no parent has a
    /// greater key.
    fn sift_up(&mut self, heap: &mut [Value], key: &ClosureVal) -> Result<(), String> {
        let Some(mut at) = heap.len().checked_sub(1) else {
            return Ok(());
        };
        let moving = self.heap_key(key, &heap[at])?;
        while at > 0 {
            let parent = (at - 1) / 2;
            if compare_values_ord(&self.heap_key(key, &heap[parent])?, &moving).is_le() {
                break;
            }
            heap.swap(parent, at);
            at = parent;
        }
        Ok(())
    }

    /// The first element of `heap` moved down to its place: no child has a
    /// smaller key.
    fn sift_down(&mut self, heap: &mut [Value], key: &ClosureVal) -> Result<(), String> {
        let Some(first) = heap.first() else {
            return Ok(());
        };
        let moving = self.heap_key(key, first)?;
        let mut at = 0;
        loop {
            let left = 2 * at + 1;
            if left >= heap.len() {
                return Ok(());
            }
            let mut child = left;
            let mut child_key = self.heap_key(key, &heap[left])?;
            if let Some(right) = heap.get(left + 1) {
                let right_key = self.heap_key(key, right)?;
                if compare_values_ord(&right_key, &child_key).is_lt() {
                    child = left + 1;
                    child_key = right_key;
                }
            }
            if compare_values_ord(&moving, &child_key).is_le() {
                return Ok(());
            }
            heap.swap(at, child);
            at = child;
        }
    }

    /// `fuzz(seeds, check)`: `check` with every seed and, when `rsc test
    /// --fuzz` chose the test, with inputs made from them until the time is
    /// up or one fails; only the first `fuzz` call of the test does that.
    fn run_fuzz(
        &mut self,
        seeds: &[Value],
        check: &ClosureVal,
        text: bool,
    ) -> Result<Value, String> {
        let settings = self.fuzz.take();
        let mut report = self.fuzz_report.take().unwrap_or_default();
        let result = if text {
            let seeds = seeds
                .iter()
                .map(|seed| match seed {
                    Value::String(text) => text.chars().collect(),
                    _ => Vec::new(),
                })
                .collect();
            self.fuzz_inputs(
                seeds,
                check,
                settings,
                &mut report,
                |chars: &[char]| Value::String(Arc::new(chars.iter().collect())),
                |chars: &[char]| fuzz::describe_text(&chars.iter().collect::<String>()),
            )
        } else {
            let seeds = seeds
                .iter()
                .map(|seed| match seed {
                    Value::Bytes(bytes) => bytes.to_vec(),
                    _ => Vec::new(),
                })
                .collect();
            self.fuzz_inputs(
                seeds,
                check,
                settings,
                &mut report,
                |bytes: &[u8]| Value::Bytes(Arc::new(bytes.to_vec())),
                fuzz::describe_bytes,
            )
        };
        if settings.is_some() || report.failing_input.is_some() {
            self.fuzz_report = Some(report);
        }
        result
    }

    fn fuzz_inputs<T: fuzz::Unit>(
        &mut self,
        seeds: Vec<Vec<T>>,
        check: &ClosureVal,
        settings: Option<FuzzSettings>,
        report: &mut FuzzReport,
        to_value: impl Fn(&[T]) -> Value,
        describe: impl Fn(&[T]) -> String,
    ) -> Result<Value, String> {
        for seed in &seeds {
            report.runs += 1;
            if let Err(err) = self.call_fuzz_check(check, to_value(seed)) {
                if rsc_diagnostics::skip_reason(&err).is_none() {
                    report.failing_input = Some(describe(seed));
                }
                return Err(err);
            }
        }
        let Some(settings) = settings else {
            return Ok(Value::Unit);
        };
        let mut rng = fuzz::Rng::new(settings.seed);
        let mut corpus = if seeds.is_empty() {
            vec![Vec::new()]
        } else {
            seeds
        };
        while std::time::Instant::now() < settings.until {
            let input = fuzz::mutate(&corpus[rng.below(corpus.len())], &corpus, &mut rng);
            report.runs += 1;
            let err = match self.call_fuzz_check(check, to_value(&input)) {
                Ok(_) => {
                    if corpus.len() < FUZZ_CORPUS_LIMIT && rng.below(8) == 0 {
                        corpus.push(input);
                    }
                    continue;
                }
                Err(err) if rsc_diagnostics::skip_reason(&err).is_some() => return Err(err),
                Err(err) => err,
            };
            let failed_at = self.error_span();
            let shrink_until = std::time::Instant::now() + FUZZ_SHRINK_TIME;
            let minimal = fuzz::minimize(input, shrink_until, |candidate| {
                self.call_fuzz_check(check, to_value(candidate)).is_err()
                    && self.error_span() == failed_at
            });
            report.failing_input = Some(describe(&minimal));
            return Err(self
                .call_fuzz_check(check, to_value(&minimal))
                .err()
                .unwrap_or(err));
        }
        Ok(Value::Unit)
    }

    /// Calls the `check` of `fuzz` with one input; whatever a failed call
    /// leaves open (mocks, a transaction, a claimed state) is put back, so
    /// that the next input starts where the test stands.
    fn call_fuzz_check(&mut self, check: &ClosureVal, input: Value) -> Result<Value, String> {
        let mocks = self.mock_stack.len();
        let transaction = self.transaction;
        let state_claimed = self.state_claimed.clone();
        *self.error_span.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let result = self.call_func(check.func_id, &[input], &check.captures);
        self.mock_stack.truncate(mocks);
        self.transaction = transaction;
        self.state_claimed = state_claimed;
        result
    }

    /// A VM for a task of `concurrent` or `concurrent_each`: it shares the
    /// program, the mocks and the variables they share, the open
    /// transaction and the host capabilities, and continues the call chain
    /// of its parent, so recursion through tasks reaches the limit like any
    /// other.
    fn task_vm(&self) -> Vm {
        Vm {
            program: self.program.clone(),
            mock_stack: self.mock_stack.clone(),
            shared_vars: self.shared_vars.clone(),
            shared_handler_lock: self.shared_handler_lock.clone(),
            in_shared_handler: self.in_shared_handler,
            host_caps: self.host_caps.clone(),
            builtin_ext: self.builtin_ext.clone(),
            lazy_takers: self.lazy_takers.clone(),
            call_depth: self.call_depth,
            transaction: self.transaction,
            state_claimed: self.state_claimed.clone(),
            error_span: self.error_span.clone(),
            field_defaults: HashMap::new(),
            deadline: self.deadline,
            fuzz: None,
            fuzz_report: None,
            stdout: Vec::new(),
            http_server: self.http_server.clone(),
            in_http_handler: self.in_http_handler,
        }
    }

    /// A VM for one request of `Http.serve` started by this one: a task VM
    /// with its own error place and call depth, outside any transaction.
    fn request_vm(&self) -> Vm {
        let mut vm = self.task_vm();
        vm.error_span = Arc::default();
        vm.call_depth = 0;
        vm.deadline = None;
        vm.transaction = None;
        vm.state_claimed = None;
        vm.in_shared_handler = false;
        vm.in_http_handler = true;
        vm
    }

    fn exec_method_by_name(
        &mut self,
        recv: &mut Value,
        method: &str,
        args: &[Value],
    ) -> Result<(bool, Value), String> {
        // User-defined `impl` methods on Struct & Enum!
        let user_type_name = match recv {
            Value::Struct(s) => Some(s.name.clone()),
            Value::Enum(e) => Some(e.enum_name.clone()),
            _ => None,
        };
        if let Some(ty_name) = user_type_name
            && let Some(&(fid, mutates)) = self
                .program
                .method_lookup
                .get(&(ty_name.clone(), method.to_string()))
        {
            let mut full_args = Vec::with_capacity(1 + args.len());
            full_args.push(if mutates {
                std::mem::replace(recv, Value::Unit)
            } else {
                recv.clone()
            });
            full_args.extend_from_slice(args);
            let (new_self, ret) = self.call_func_with_self(fid, full_args, &[])?;
            if mutates {
                if let Some(updated) = new_self {
                    *recv = updated;
                }
                return Ok((true, ret));
            }
            return Ok((false, ret));
        }

        if method == "clone" {
            return Ok((false, recv.clone()));
        }
        // Built-in value methods
        match (recv, method) {
            (
                receiver @ (Value::Int(_)
                | Value::Float(_)
                | Value::Decimal(_)
                | Value::BigInt(_)
                | Value::Duration(_)
                | Value::String(_)
                | Value::Date(_)
                | Value::DateTime(_)),
                "compare",
            ) => {
                let other = args.first().ok_or("compare takes one value")?;
                let order = compare_values_ord(receiver, other) as i64;
                Ok((false, Value::Int(order)))
            }
            (
                receiver @ (Value::Int(_)
                | Value::Float(_)
                | Value::Decimal(_)
                | Value::BigInt(_)
                | Value::Duration(_)
                | Value::String(_)
                | Value::Date(_)
                | Value::DateTime(_)),
                "min" | "max",
            ) => {
                let other = args.first().ok_or("min and max take one value")?;
                let receiver_first = compare_values_ord(receiver, other).is_le();
                let chosen = if receiver_first == (method == "min") {
                    receiver.clone()
                } else {
                    other.clone()
                };
                Ok((false, chosen))
            }
            (Value::Int(n), "abs") => n
                .checked_abs()
                .map(|n| (false, Value::Int(n)))
                .ok_or_else(|| "Int overflow in `abs`".to_string()),
            (Value::Int(n), "wrapping_add" | "wrapping_sub" | "wrapping_mul") => {
                let Some(Value::Int(other)) = args.first() else {
                    return Err(format!("`{method}` expects an `Int`"));
                };
                let result = match method {
                    "wrapping_add" => n.wrapping_add(*other),
                    "wrapping_sub" => n.wrapping_sub(*other),
                    _ => n.wrapping_mul(*other),
                };
                Ok((false, Value::Int(result)))
            }
            (Value::BigInt(n), _) if big_int::is_method(method) => {
                big_int::method(n, method, args).map(|value| (false, value))
            }
            (Value::Int(n), "to_base") => {
                let Some(Value::Int(base)) = args.first() else {
                    return Err("to_base expects Int".into());
                };
                let base = text::checked_base(*base, "to_base")?;
                Ok((false, Value::String(Arc::new(text::int_to_base(*n, base)))))
            }
            (Value::Float(v), "to_fixed" | "to_exponential") => {
                let Some(Value::Int(places)) = args.first() else {
                    return Err(format!("{method} expects Int"));
                };
                let digits = usize::try_from(*places)
                    .ok()
                    .filter(|digits| *digits <= 100)
                    .ok_or_else(|| {
                        format!(
                            "`{method}` needs a number of fractional digits from 0 to 100, found {places}"
                        )
                    })?;
                let written = if method == "to_fixed" {
                    format!("{v:.digits$}")
                } else {
                    format!("{v:.digits$e}")
                };
                Ok((false, Value::String(Arc::new(written))))
            }
            (Value::Float(v), "abs") => Ok((false, Value::Float(v.abs()))),
            (Value::Int(n), _) if math::is_int_method(method) => {
                math::int_method(*n, method, args).map(|value| (false, value))
            }
            (Value::Float(v), _) if math::is_float_method(method) => {
                math::float_method(*v, method, args).map(|value| (false, value))
            }
            (Value::Decimal(d), "abs") => {
                let magnitude = if d.mantissa < 0 {
                    d.checked_neg().ok_or("Decimal overflow in `abs`")?
                } else {
                    *d
                };
                Ok((false, Value::Decimal(magnitude)))
            }
            (Value::Float(v), "ceil" | "floor" | "round") => {
                let whole = match method {
                    "ceil" => v.ceil(),
                    "floor" => v.floor(),
                    _ => v.round(),
                };
                float_to_int(whole)
                    .map(|n| (false, Value::Int(n)))
                    .ok_or_else(|| format!("`{method}`: {v} does not fit into an `Int`"))
            }
            (Value::Decimal(d), "ceil" | "floor") => {
                let whole = if method == "ceil" {
                    d.ceil_to_int()
                } else {
                    d.floor_to_int()
                };
                whole
                    .map(|n| (false, Value::Int(n)))
                    .ok_or_else(|| format!("`{method}`: {d} does not fit into an `Int`"))
            }
            (Value::Decimal(d), "round") => {
                let Value::Int(places) = args[0] else {
                    return Err("round expects Int".into());
                };
                let digits = u8::try_from(places)
                    .ok()
                    .filter(|digits| *digits <= Decimal::MAX_ROUND_PLACES)
                    .ok_or_else(|| {
                        format!(
                            "`round` needs a number of fractional digits from 0 to {}, found {places}",
                            Decimal::MAX_ROUND_PLACES
                        )
                    })?;
                let rounded = d.round(digits).ok_or("Decimal overflow in `round`")?;
                Ok((false, Value::Decimal(rounded)))
            }

            // String
            (Value::String(s), "len") => Ok((false, Value::Int(s.chars().count() as i64))),
            (Value::String(s), "is_empty") => Ok((false, Value::Bool(s.is_empty()))),
            (Value::String(s), _) if is_text_method(method) => {
                text_method(s, method, args).map(|value| (false, value))
            }

            // Bytes, DateTime, Html
            (Value::Bytes(b), "is_utf8") => {
                Ok((false, Value::Bool(std::str::from_utf8(b).is_ok())))
            }
            (Value::Bytes(b), "len") => Ok((false, Value::Int(b.len() as i64))),
            (Value::Bytes(b), _) if bytes::METHODS.contains(&method) => {
                bytes::method(b, method, args).map(|value| (false, value))
            }
            (Value::Bytes(b), "read_int" | "read_uint") => {
                let (Some(Value::Int(offset)), Some(Value::Int(size))) =
                    (args.first(), args.get(1))
                else {
                    return Err(format!("`{method}` expects (Int, Int)"));
                };
                let little_endian = matches!(args.get(2), Some(Value::Bool(true)));
                let read = binary::read(b, method, *offset, *size, little_endian)?;
                Ok((false, Value::Option(read.map(|n| Box::new(Value::Int(n))))))
            }
            (Value::Bytes(b), "read_varint" | "read_uvarint") => {
                let Some(Value::Int(offset)) = args.first() else {
                    return Err(format!("`{method}` expects Int"));
                };
                Ok((false, binary::read_varint_value(b, method, *offset)))
            }
            (Value::Bytes(b), _) if encoding::ENCODE_METHODS.contains(&method) => {
                let padded = !matches!(args.first(), Some(Value::Bool(false)));
                Ok((
                    false,
                    Value::String(Arc::new(encoding::encode(method, b, padded))),
                ))
            }
            (Value::Bytes(b), "to_utf8") => Ok((
                false,
                Value::String(Arc::new(String::from_utf8_lossy(b).into_owned())),
            )),
            (Value::DateTime(ts), "unix") => i64::try_from(ts.div_euclid(time::NANOS_PER_SECOND))
                .map(|seconds| (false, Value::Int(seconds)))
                .map_err(|_| "DateTime is too far from 1970 for `unix`".to_string()),
            (Value::DateTime(ts), "to_iso") => {
                Ok((false, Value::String(Arc::new(time::format_iso(*ts)))))
            }
            (
                receiver @ (Value::DateTime(_)
                | Value::Date(_)
                | Value::Duration(_)
                | Value::Zone(_)),
                _,
            ) if is_time_method(receiver, method) => {
                time_method(receiver, method, args).map(|value| (false, value))
            }
            (Value::Html(h), "render") => Ok((false, Value::String(Arc::new(h.render())))),

            // List<T>
            (Value::List(items), "len") => Ok((false, Value::Int(items.len() as i64))),
            (Value::List(items), "is_empty") => Ok((false, Value::Bool(items.is_empty()))),
            (Value::List(items), "push") => {
                Arc::make_mut(items).push(args[0].clone());
                Ok((true, Value::Unit))
            }
            (Value::List(items), "pop") => {
                let popped = Arc::make_mut(items).pop().map(Box::new);
                Ok((true, Value::Option(popped)))
            }
            (Value::List(items), "contains") => {
                Ok((false, Value::Bool(items.iter().any(|x| x == &args[0]))))
            }
            (Value::List(items), "join") => {
                let Value::String(sep) = &args[0] else {
                    return Err("List.join expects String separator".into());
                };
                let joined = items
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(sep.as_str());
                Ok((false, Value::String(Arc::new(joined))))
            }
            (Value::List(items), "sum") => {
                if items.is_empty() {
                    return Ok((false, Value::Decimal(Decimal::from_int(0))));
                }
                match &items[0] {
                    Value::Int(_) => {
                        let mut acc = 0i64;
                        for x in items.iter() {
                            if let Value::Int(n) = x {
                                acc = acc.checked_add(*n).ok_or("Int overflow in sum()")?;
                            }
                        }
                        Ok((false, Value::Int(acc)))
                    }
                    Value::Float(_) => {
                        let mut acc = 0.0f64;
                        for x in items.iter() {
                            if let Value::Float(n) = x {
                                acc += *n;
                            }
                        }
                        Ok((false, Value::Float(acc)))
                    }
                    Value::Decimal(_) => {
                        let mut acc = Decimal::from_int(0);
                        for x in items.iter() {
                            if let Value::Decimal(d) = x {
                                acc = acc.checked_add(*d).ok_or("Decimal overflow in sum()")?;
                            }
                        }
                        Ok((false, Value::Decimal(acc)))
                    }
                    other => Err(format!("cannot call sum() on list of `{other}`")),
                }
            }
            (Value::List(items), "group_by") => {
                let Value::Closure(cl) = &args[0] else {
                    return Err("List.group_by expects a closure".into());
                };
                let snapshot = items.clone();
                let mut groups: indexmap::IndexMap<Value, Vec<Value>> = indexmap::IndexMap::new();
                for item in snapshot.iter() {
                    let key =
                        self.call_func(cl.func_id, std::slice::from_ref(item), &cl.captures)?;
                    groups.entry(key).or_default().push(item.clone());
                }
                let entries = groups
                    .into_iter()
                    .map(|(k, vs)| (k, Value::List(Arc::new(vs))))
                    .collect();
                Ok((false, Value::Map(Arc::new(entries))))
            }
            (Value::List(items), "sort_by") => {
                let Value::Closure(cl) = &args[0] else {
                    return Err("List.sort_by expects a closure".into());
                };
                let sorted = self.merge_sort_by(cl, (**items).clone())?;
                Ok((false, Value::List(Arc::new(sorted))))
            }
            (Value::List(items), "sort_by_key") => {
                let Value::Closure(cl) = &args[0] else {
                    return Err("List.sort_by_key expects a closure".into());
                };
                let mut keyed: Vec<(Value, Value)> = Vec::with_capacity(items.len());
                for item in items.iter() {
                    let k = self.call_func(cl.func_id, std::slice::from_ref(item), &cl.captures)?;
                    keyed.push((k, item.clone()));
                }
                keyed.sort_by(|(a, _), (b, _)| compare_values_ord(a, b));
                let out = keyed.into_iter().map(|(_, v)| v).collect();
                Ok((false, Value::List(Arc::new(out))))
            }
            (Value::List(items), "any") => {
                let Value::Closure(cl) = &args[0] else {
                    return Err("List.any expects a closure".into());
                };
                let snapshot = items.clone();
                for item in snapshot.iter() {
                    if self.call_func(cl.func_id, std::slice::from_ref(item), &cl.captures)?
                        == Value::Bool(true)
                    {
                        return Ok((false, Value::Bool(true)));
                    }
                }
                Ok((false, Value::Bool(false)))
            }
            (Value::List(items), "all") => {
                let Value::Closure(cl) = &args[0] else {
                    return Err("List.all expects a closure".into());
                };
                let snapshot = items.clone();
                for item in snapshot.iter() {
                    if self.call_func(cl.func_id, std::slice::from_ref(item), &cl.captures)?
                        != Value::Bool(true)
                    {
                        return Ok((false, Value::Bool(false)));
                    }
                }
                Ok((false, Value::Bool(true)))
            }
            (Value::List(items), "find") => {
                let Value::Closure(cl) = &args[0] else {
                    return Err("List.find expects a closure".into());
                };
                let snapshot = items.clone();
                for item in snapshot.iter() {
                    if self.call_func(cl.func_id, std::slice::from_ref(item), &cl.captures)?
                        == Value::Bool(true)
                    {
                        return Ok((false, Value::Option(Some(Box::new(item.clone())))));
                    }
                }
                Ok((false, Value::Option(None)))
            }
            (Value::List(items), "fold") => {
                let mut acc = args[0].clone();
                let Value::Closure(cl) = &args[1] else {
                    return Err("List.fold expects a closure as second argument".into());
                };
                let snapshot = items.clone();
                for item in snapshot.iter() {
                    acc = self.call_func(cl.func_id, &[acc, item.clone()], &cl.captures)?;
                }
                Ok((false, acc))
            }

            (Value::List(items), "index_of") => Ok((
                false,
                Value::Option(
                    items
                        .iter()
                        .position(|x| x == &args[0])
                        .map(|at| Box::new(Value::Int(at as i64))),
                ),
            )),
            (Value::List(items), "reverse") => {
                let mut reversed = std::mem::take(Arc::make_mut(items));
                reversed.reverse();
                Ok((false, Value::List(Arc::new(reversed))))
            }
            (Value::List(items), "slice") => {
                let (Some(Value::Int(start)), Some(Value::Int(end))) = (args.first(), args.get(1))
                else {
                    return Err("List.slice expects Int positions".into());
                };
                let from = usize::try_from(*start).unwrap_or(0).min(items.len());
                let to = usize::try_from(*end)
                    .unwrap_or(usize::MAX)
                    .min(items.len())
                    .max(from);
                Ok((false, Value::List(Arc::new(items[from..to].to_vec()))))
            }
            (Value::List(items), "dedupe") => {
                let mut kept = std::mem::take(Arc::make_mut(items));
                kept.dedup();
                Ok((false, Value::List(Arc::new(kept))))
            }
            (Value::List(items), "chunk") => {
                let Some(Value::Int(size)) = args.first() else {
                    return Err("List.chunk expects an Int size".into());
                };
                let size = usize::try_from(*size)
                    .ok()
                    .filter(|size| *size >= 1)
                    .ok_or("a chunk holds one element or more")?;
                let chunks = items
                    .chunks(size)
                    .map(|chunk| Value::List(Arc::new(chunk.to_vec())))
                    .collect();
                Ok((false, Value::List(Arc::new(chunks))))
            }
            (Value::List(items), "binary_search") => {
                let at = items.partition_point(|x| compare_values_ord(x, &args[0]).is_lt());
                let found = items
                    .get(at)
                    .is_some_and(|x| compare_values_ord(x, &args[0]).is_eq());
                Ok((
                    false,
                    Value::Tuple(Arc::new(vec![Value::Int(at as i64), Value::Bool(found)])),
                ))
            }
            (Value::List(items), "is_sorted") => Ok((
                false,
                Value::Bool(items.is_sorted_by(|a, b| compare_values_ord(a, b).is_le())),
            )),
            (Value::List(items), "min" | "max") => {
                let extreme = if method == "min" {
                    items.iter().min_by(|a, b| compare_values_ord(a, b))
                } else {
                    items.iter().max_by(|a, b| compare_values_ord(a, b))
                };
                Ok((false, Value::Option(extreme.cloned().map(Box::new))))
            }
            (Value::List(items), "heap_push" | "heap_pop") => {
                let Some(Value::Closure(key)) = args.last() else {
                    return Err(format!("List.{method} expects a key function"));
                };
                let key = key.clone();
                let mut heap = std::mem::take(Arc::make_mut(items));
                if method == "heap_push" {
                    heap.push(args[0].clone());
                    self.sift_up(&mut heap, &key)?;
                } else if heap.len() > 1 {
                    let last = heap.len() - 1;
                    heap.swap(0, last);
                    heap.pop();
                    self.sift_down(&mut heap, &key)?;
                } else {
                    heap.clear();
                }
                Ok((false, Value::List(Arc::new(heap))))
            }

            // Map<K, V>
            (Value::Map(entries), "len") => Ok((false, Value::Int(entries.len() as i64))),
            (Value::Map(entries), "is_empty") => Ok((false, Value::Bool(entries.is_empty()))),
            (Value::Map(entries), "contains_key") => {
                Ok((false, Value::Bool(entries.contains_key(&args[0]))))
            }
            (Value::Map(entries), "keys") => {
                let ks = entries.keys().cloned().collect();
                Ok((false, Value::List(Arc::new(ks))))
            }
            (Value::Map(entries), "merge") => {
                let Some(Value::Map(other)) = args.first() else {
                    return Err("Map.merge expects a Map".into());
                };
                let mut merged = std::mem::take(Arc::make_mut(entries));
                merged.extend(other.iter().map(|(k, v)| (k.clone(), v.clone())));
                Ok((false, Value::Map(Arc::new(merged))))
            }
            (Value::Map(entries), "values") => {
                let vs = entries.values().cloned().collect();
                Ok((false, Value::List(Arc::new(vs))))
            }
            (Value::Map(entries), "remove") => {
                let removed = Arc::make_mut(entries).shift_remove(&args[0]);
                Ok((true, Value::Option(removed.map(Box::new))))
            }

            (other, _) => Err(format!("no method `{method}` on value `{other}`")),
        }
    }
}

enum ResolvedStep {
    Field(String),
    Index(Value),
}

/// The values of the argument registers of a call, moved out of them: they
/// belong to the call alone, and a copy left behind would make the next
/// change of a list passed as an argument copy it whole.
fn take_arguments(regs: &mut [Value], args: &[Reg]) -> Vec<Value> {
    args.iter()
        .map(|&r| std::mem::replace(&mut regs[r as usize], Value::Unit))
        .collect()
}

fn resolve_steps(steps: &[LValueStep], regs: &[Value]) -> Vec<ResolvedStep> {
    steps
        .iter()
        .map(|s| match s {
            LValueStep::Field(f) => ResolvedStep::Field(f.clone()),
            LValueStep::Index(ir) => ResolvedStep::Index(regs[*ir as usize].clone()),
        })
        .collect()
}

/// `x = x.method(args)` (or `x.f = x.f.method(args)`) where no argument
/// reads `x`: the method, its
/// arguments and the span of the call. The receiver can be moved out of
/// `x` for the call, so a method that builds a new list from it reuses it.
fn rebuilt_by_a_method<'a>(
    target: &IrLValue,
    value: &'a IrExpr,
) -> Option<(Option<rsc_diagnostics::Span>, &'a str, &'a [IrExpr])> {
    let mut root = target;
    while let IrLValue::Field { base, .. } = root {
        root = base;
    }
    let IrLValue::Var(name) = root else {
        return None;
    };
    let (span, call) = match value {
        IrExpr::Located { span, expr } => (Some(*span), &**expr),
        other => (None, other),
    };
    let IrExpr::CallMethodByName {
        method,
        receiver,
        args,
        ..
    } = call
    else {
        return None;
    };
    let mut read = BTreeSet::new();
    for arg in args {
        collect_free_vars(arg, &mut read);
    }
    (reads_the_place(target, receiver) && !read.contains(name)).then_some((
        span,
        method.as_str(),
        args.as_slice(),
    ))
}

/// Whether `read` reads the variable or field `place` names.
fn reads_the_place(place: &IrLValue, read: &IrExpr) -> bool {
    match (place, read) {
        (IrLValue::Var(name), IrExpr::Var(read)) => name == read,
        (
            IrLValue::Field { base, field },
            IrExpr::GetField {
                base: read,
                field: read_field,
            },
        ) => field == read_field && reads_the_place(base, read),
        _ => false,
    }
}

/// The value at a place, read without changing it.
fn read_at_path(target: &Value, steps: &[ResolvedStep]) -> Result<Value, String> {
    let mut value = target.clone();
    for step in steps {
        value = match (&value, step) {
            (Value::Struct(s), ResolvedStep::Field(fname)) => {
                match s.fields.iter().find(|(k, _)| k == fname) {
                    Some((_, Value::Lazy(lazy))) => lazy.settle()?,
                    Some((_, value)) => value.clone(),
                    None => return Err(format!("missing field `{fname}`")),
                }
            }
            _ => return Err("invalid mutation target".into()),
        };
    }
    Ok(value)
}

/// The built-in methods that change the list or the map they are called on.
const BUILTIN_CHANGING_METHODS: &[&str] = &["pop", "push", "remove"];

/// Whether `place.method(args)` can take the receiver out of its place for
/// the call: no argument assigns to the place's variable, which would
/// otherwise see the receiver as it was before the arguments ran.
fn no_argument_assigns_the_place(place: &IrLValue, args: &[IrExpr]) -> bool {
    let mut root = place;
    while let IrLValue::Field { base, .. } | IrLValue::Index { base, .. } = root {
        root = base;
    }
    let IrLValue::Var(name) = root else {
        return false;
    };
    args.iter()
        .all(|arg| !collect_written_vars(arg).contains(name))
}

/// The value at a place, taken out of it (`Unit` is left behind), copying
/// only the containers on the way that another value still shares.
fn take_at_path(target: &mut Value, steps: &[ResolvedStep]) -> Result<Value, String> {
    let Some((first, rest)) = steps.split_first() else {
        return match std::mem::replace(target, Value::Unit) {
            Value::Lazy(lazy) => lazy.settle(),
            value => Ok(value),
        };
    };
    match (target, first) {
        (Value::Struct(arc_s), ResolvedStep::Field(fname)) => {
            let (_, slot) = Arc::make_mut(arc_s)
                .fields
                .iter_mut()
                .find(|(k, _)| k == fname)
                .ok_or_else(|| format!("missing field `{fname}`"))?;
            take_at_path(slot, rest)
        }
        (Value::Map(arc_m), ResolvedStep::Index(key)) => {
            let slot = Arc::make_mut(arc_m)
                .get_mut(key)
                .ok_or_else(|| format!("key {} is not in the map", key.debug_str()))?;
            take_at_path(slot, rest)
        }
        (Value::List(arc_l), ResolvedStep::Index(Value::Int(idx))) => {
            let l_mut = Arc::make_mut(arc_l);
            let len = l_mut.len();
            let slot = usize::try_from(*idx)
                .ok()
                .and_then(|i| l_mut.get_mut(i))
                .ok_or_else(|| {
                    format!("index {idx} is out of bounds for a list of length {len}")
                })?;
            take_at_path(slot, rest)
        }
        _ => Err("invalid mutation target".into()),
    }
}

fn compare_values_ord(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => match (x.is_nan(), y.is_nan()) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (false, false) => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal),
        },
        (Value::Decimal(x), Value::Decimal(y)) => x.cmp(y),
        (Value::BigInt(x), Value::BigInt(y)) => x.cmp(y),
        (Value::String(x), Value::String(y)) => x.cmp(y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::DateTime(x), Value::DateTime(y)) => x.cmp(y),
        (Value::Duration(x), Value::Duration(y)) => x.cmp(y),
        (Value::Date(x), Value::Date(y)) => x.cmp(y),
        _ => a.to_string().cmp(&b.to_string()),
    }
}

fn mutate_cow_path(
    target: &mut Value,
    steps: &[ResolvedStep],
    new_val: Value,
) -> Result<(), String> {
    let Some((first, rest)) = steps.split_first() else {
        *target = new_val;
        return Ok(());
    };
    match (target, first) {
        (Value::Struct(arc_s), ResolvedStep::Field(fname)) => {
            let s_mut = Arc::make_mut(arc_s);
            let (_, slot) = s_mut
                .fields
                .iter_mut()
                .find(|(k, _)| k == fname)
                .ok_or_else(|| format!("missing field `{fname}`"))?;
            mutate_cow_path(slot, rest, new_val)
        }
        (Value::Map(arc_m), ResolvedStep::Index(key)) => {
            let m_mut = Arc::make_mut(arc_m);
            if rest.is_empty() {
                m_mut.insert(key.clone(), new_val);
                Ok(())
            } else {
                let slot = m_mut
                    .get_mut(key)
                    .ok_or_else(|| format!("key {} is not in the map", key.debug_str()))?;
                mutate_cow_path(slot, rest, new_val)
            }
        }
        (Value::List(arc_l), ResolvedStep::Index(Value::Int(idx))) => {
            let l_mut = Arc::make_mut(arc_l);
            let i = *idx as usize;
            if i >= l_mut.len() {
                return Err(format!(
                    "index {idx} is out of bounds for a list of length {}",
                    l_mut.len()
                ));
            }
            mutate_cow_path(&mut l_mut[i], rest, new_val)
        }
        _ => Err("invalid mutation target".into()),
    }
}

fn push_html_value(val: &Value, out: &mut Vec<HtmlNode>) {
    match val {
        Value::Unit | Value::Option(None) => {}
        Value::Option(Some(inner)) => push_html_value(inner, out),
        Value::Html(node) => out.push((**node).clone()),
        Value::List(items) => {
            for item in items.iter() {
                push_html_value(item, out);
            }
        }
        other => out.push(HtmlNode::EscapedText(other.to_string())),
    }
}

fn match_pattern(val: &Value, pat: &IrPattern, out: &mut Vec<Value>) -> bool {
    let checkpoint = out.len();
    let matched = match pat {
        IrPattern::Wildcard => true,
        IrPattern::Bind(_) => {
            out.push(val.clone());
            true
        }
        IrPattern::Bool(b) => val == &Value::Bool(*b),
        IrPattern::Int(n) => val == &Value::Int(*n),
        IrPattern::String(s) => matches!(val, Value::String(vs) if vs.as_str() == s),
        IrPattern::Tuple(ps) => {
            if let Value::Tuple(vs) = val {
                vs.len() == ps.len()
                    && vs
                        .iter()
                        .zip(ps.iter())
                        .all(|(v, p)| match_pattern(v, p, out))
            } else {
                false
            }
        }
        IrPattern::List { elements, has_rest } => {
            if let Value::List(vs) = val {
                let len_ok = if *has_rest {
                    vs.len() >= elements.len()
                } else {
                    vs.len() == elements.len()
                };
                len_ok
                    && vs
                        .iter()
                        .zip(elements.iter())
                        .all(|(v, p)| match_pattern(v, p, out))
            } else {
                false
            }
        }
        IrPattern::OptionNone => matches!(val, Value::Option(None)),
        IrPattern::OptionSome(sub) => {
            if let Value::Option(Some(inner)) = val {
                match_pattern(inner, sub, out)
            } else {
                false
            }
        }
        IrPattern::ResultOk(sub) => {
            if let Value::Result {
                is_ok: true,
                val: inner,
            } = val
            {
                match_pattern(inner, sub, out)
            } else {
                false
            }
        }
        IrPattern::ResultErr(sub) => {
            if let Value::Result {
                is_ok: false,
                val: inner,
            } = val
            {
                match_pattern(inner, sub, out)
            } else {
                false
            }
        }
        IrPattern::Enum {
            enum_name,
            variant,
            payload,
        } => {
            if let Value::Enum(e) = val {
                if enum_name.as_ref().is_some_and(|en| en != &e.enum_name) || &e.variant != variant
                {
                    false
                } else {
                    match (payload, &e.data) {
                        (IrEnumPatternPayload::Unit, EnumData::Unit) => true,
                        (IrEnumPatternPayload::Tuple(ps), EnumData::Tuple(vs)) => {
                            ps.len() == vs.len()
                                && vs
                                    .iter()
                                    .zip(ps.iter())
                                    .all(|(v, p)| match_pattern(v, p, out))
                        }
                        (IrEnumPatternPayload::Struct(fps), EnumData::Struct(fvs)) => {
                            fps.iter().all(|(fname, sub_pat)| {
                                fvs.iter()
                                    .find(|(k, _)| k == fname)
                                    .is_some_and(|(_, fv)| match_pattern(fv, sub_pat, out))
                            })
                        }
                        _ => false,
                    }
                }
            } else {
                false
            }
        }
    };

    if !matched {
        out.truncate(checkpoint);
    }
    matched
}

fn eval_binary(op: IrBinOp, lhs: &Value, rhs: &Value) -> Result<Value, String> {
    match op {
        IrBinOp::Eq => Ok(Value::Bool(lhs == rhs)),
        IrBinOp::NotEq => Ok(Value::Bool(lhs != rhs)),
        IrBinOp::Add => match (lhs, rhs) {
            (Value::Int(a), Value::Int(b)) => {
                Ok(Value::Int(a.checked_add(*b).ok_or("Int overflow in `+`")?))
            }
            (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a + b)),
            (Value::Decimal(a), Value::Decimal(b)) => Ok(Value::Decimal(
                a.checked_add(*b).ok_or("Decimal overflow in `+`")?,
            )),
            (Value::String(a), Value::String(b)) => Ok(Value::String(Arc::new(format!("{a}{b}")))),
            (Value::Bytes(a), Value::Bytes(b)) => {
                let mut combined = Vec::with_capacity(a.len() + b.len());
                combined.extend_from_slice(a);
                combined.extend_from_slice(b);
                Ok(Value::Bytes(Arc::new(combined)))
            }
            (Value::List(a), Value::List(b)) => {
                let mut combined = (**a).clone();
                combined.extend(b.iter().cloned());
                Ok(Value::List(Arc::new(combined)))
            }
            (Value::Duration(a), Value::Duration(b)) => Ok(Value::Duration(
                a.checked_add(*b).ok_or("Duration overflow in `+`")?,
            )),
            (Value::DateTime(a), Value::Duration(b)) => Ok(Value::DateTime(
                a.checked_add(i128::from(*b)).ok_or("DateTime overflow in `+`")?,
            )),
            (Value::BigInt(a), Value::BigInt(b)) => Ok(Value::BigInt(Arc::new(a.as_ref() + b.as_ref()))),
            _ => Err(format!("invalid `+` between `{lhs}` and `{rhs}`")),
        },
        IrBinOp::Sub => match (lhs, rhs) {
            (Value::Int(a), Value::Int(b)) => {
                Ok(Value::Int(a.checked_sub(*b).ok_or("Int overflow in `-`")?))
            }
            (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a - b)),
            (Value::Decimal(a), Value::Decimal(b)) => Ok(Value::Decimal(
                a.checked_sub(*b).ok_or("Decimal overflow in `-`")?,
            )),
            (Value::Duration(a), Value::Duration(b)) => Ok(Value::Duration(
                a.checked_sub(*b).ok_or("Duration overflow in `-`")?,
            )),
            (Value::DateTime(a), Value::Duration(b)) => Ok(Value::DateTime(
                a.checked_sub(i128::from(*b)).ok_or("DateTime overflow in `-`")?,
            )),
            (Value::DateTime(a), Value::DateTime(b)) => a
                .checked_sub(*b)
                .and_then(|d| i64::try_from(d).ok())
                .map(Value::Duration)
                .ok_or_else(|| {
                    "the time between the two DateTimes is longer than a Duration holds (about 292 years)"
                        .to_string()
                }),
            (Value::BigInt(a), Value::BigInt(b)) => Ok(Value::BigInt(Arc::new(a.as_ref() - b.as_ref()))),
            _ => Err(format!("invalid `-` between `{lhs}` and `{rhs}`")),
        },
        IrBinOp::Mul => match (lhs, rhs) {
            (Value::Int(a), Value::Int(b)) => {
                Ok(Value::Int(a.checked_mul(*b).ok_or("Int overflow in `*`")?))
            }
            (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a * b)),
            (Value::Decimal(a), Value::Decimal(b)) => Ok(Value::Decimal(
                a.checked_mul(*b).ok_or("Decimal overflow in `*`")?,
            )),
            (Value::Duration(a), Value::Int(b)) => Ok(Value::Duration(
                a.checked_mul(*b).ok_or("Duration overflow in `*`")?,
            )),
            (Value::BigInt(a), Value::BigInt(b)) => Ok(Value::BigInt(Arc::new(a.as_ref() * b.as_ref()))),
            _ => Err(format!("invalid `*` between `{lhs}` and `{rhs}`")),
        },
        IrBinOp::Div => match (lhs, rhs) {
            (Value::Int(_), Value::Int(0)) => Err("division by zero".into()),
            (Value::Int(a), Value::Int(b)) => {
                Ok(Value::Int(a.checked_div(*b).ok_or("Int overflow in `/`")?))
            }
            (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a / b)),
            (Value::Decimal(_), Value::Decimal(b)) if *b == Decimal::from_int(0) => {
                Err("division by zero".into())
            }
            (Value::Decimal(a), Value::Decimal(b)) => Ok(Value::Decimal(
                a.checked_div(*b).ok_or("Decimal overflow in `/`")?,
            )),
            (Value::Duration(_), Value::Int(0)) => Err("division by zero".into()),
            (Value::Duration(a), Value::Int(b)) => Ok(Value::Duration(
                a.checked_div(*b).ok_or("Duration overflow in `/`")?,
            )),
            (Value::BigInt(_), Value::BigInt(b)) if b.is_zero() => Err("division by zero".into()),
            (Value::BigInt(a), Value::BigInt(b)) => {
                Ok(Value::BigInt(Arc::new(a.as_ref() / b.as_ref())))
            }
            _ => Err(format!("invalid `/` between `{lhs}` and `{rhs}`")),
        },
        IrBinOp::Rem => match (lhs, rhs) {
            (Value::Int(_), Value::Int(0)) => Err("remainder by zero".into()),
            // `wrapping_rem` only differs for the smallest `Int` and `-1`,
            // where the remainder is 0 and the plain `%` would panic.
            (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a.wrapping_rem(*b))),
            (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a % b)),
            (Value::Decimal(_), Value::Decimal(b)) if *b == Decimal::from_int(0) => {
                Err("division by zero".into())
            }
            (Value::Decimal(a), Value::Decimal(b)) => Ok(Value::Decimal(
                a.checked_rem(*b).ok_or("Decimal overflow in `%`")?,
            )),
            (Value::BigInt(_), Value::BigInt(b)) if b.is_zero() => Err("remainder by zero".into()),
            (Value::BigInt(a), Value::BigInt(b)) => {
                Ok(Value::BigInt(Arc::new(a.as_ref() % b.as_ref())))
            }
            _ => Err(format!("invalid `%` between `{lhs}` and `{rhs}`")),
        },
        IrBinOp::Lt | IrBinOp::LtEq | IrBinOp::Gt | IrBinOp::GtEq => {
            let ord = match (lhs, rhs) {
                (Value::Int(a), Value::Int(b)) => a.partial_cmp(b),
                (Value::Float(a), Value::Float(b)) => a.partial_cmp(b),
                (Value::Decimal(a), Value::Decimal(b)) => a.partial_cmp(b),
                (Value::BigInt(a), Value::BigInt(b)) => a.partial_cmp(b),
                (Value::String(a), Value::String(b)) => a.partial_cmp(b),
                (Value::DateTime(a), Value::DateTime(b)) => a.partial_cmp(b),
                (Value::Duration(a), Value::Duration(b)) => a.partial_cmp(b),
                (Value::Date(a), Value::Date(b)) => a.partial_cmp(b),
                _ => None,
            }
            .ok_or_else(|| format!("cannot order `{lhs}` and `{rhs}`"))?;

            let res = match op {
                IrBinOp::Lt => ord.is_lt(),
                IrBinOp::LtEq => ord.is_le(),
                IrBinOp::Gt => ord.is_gt(),
                IrBinOp::GtEq => ord.is_ge(),
                _ => unreachable!(),
            };
            Ok(Value::Bool(res))
        }
        IrBinOp::BitAnd | IrBinOp::BitOr | IrBinOp::BitXor | IrBinOp::Shl | IrBinOp::Shr => {
            let (Value::Int(a), Value::Int(b)) = (lhs, rhs) else {
                return Err(format!("invalid bit operation between `{lhs}` and `{rhs}`"));
            };
            Ok(Value::Int(match op {
                IrBinOp::BitAnd => a & b,
                IrBinOp::BitOr => a | b,
                IrBinOp::BitXor => a ^ b,
                IrBinOp::Shl => math::shift_left(*a, *b, "<<")?,
                _ => math::shift_right(*a, *b, false, ">>")?,
            }))
        }
        IrBinOp::And | IrBinOp::Or => unreachable!("short-circuited in bytecode compiler"),
    }
}

/// Minimal civil-calendar UTC ISO-8601 formatter (`YYYY-MM-DDTHH:MM:SSZ`) with zero external crates.
/// A text as a string literal: quotes, backslashes, line breaks, other
/// control characters and `${` escaped.
pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            control if control.is_control() => {
                out.push_str(&format!("\\u{{{:x}}}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A `Response` of `std/http` is built only with a status it can be sent
/// with, so the error names the place it is built at, not the server.
fn check_response_status(name: &str, fields: &[(String, Value)]) -> Result<(), String> {
    if name != "Response" {
        return Ok(());
    }
    let field = |wanted: &str| fields.iter().find(|(field, _)| field == wanted);
    if field("headers").is_none() || field("raw_body").is_none() {
        return Ok(());
    }
    match field("status") {
        Some((_, Value::Int(status))) if !(100..=599).contains(status) => Err(format!(
            "{status} is not an HTTP status; use one from 100 to 599, such as 200, 404 or 500"
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsc_ir::{lower_module, lower_module_covering};
    use rsc_parser::parse_source;
    use rsc_typeck::check_module;

    /// What the pass over the standard modules does with `json::name(...)`
    /// before the type checker sees a program.
    fn call_json_functions(module: &mut rsc_parser::ast::Module) {
        use rsc_parser::ast::Expr;
        for item in &mut module.items {
            rsc_parser::visit::for_each_expr_mut(item, &mut |expr| {
                let Expr::Call {
                    callee,
                    type_args,
                    args,
                    span,
                } = expr
                else {
                    return;
                };
                let Expr::Path(segments, _) = callee.as_ref() else {
                    return;
                };
                let [module, function] = segments.as_slice() else {
                    return;
                };
                if module != "json" {
                    return;
                }
                *expr = Expr::MethodCall {
                    receiver: Box::new(Expr::Ident(
                        rsc_diagnostics::JSON_FUNCTIONS.to_string(),
                        *span,
                    )),
                    method: function.clone(),
                    optional: false,
                    type_args: std::mem::take(type_args),
                    args: std::mem::take(args),
                    span: *span,
                };
            });
        }
    }

    /// The methods of `std/list`, `std/map` and `std/text`, which the VM
    /// provides; the checker takes them from the standard modules, which this
    /// crate does not depend on, so the tests read the files the contracts of
    /// those modules are made of.
    const STD_COLLECTION_METHODS: &str = concat!(
        include_str!("../../leafs/src/contracts/std_list.rsx"),
        include_str!("../../leafs/src/contracts/std_map.rsx"),
        include_str!("../../leafs/src/contracts/std_text.rsx"),
    );

    fn run_rsx_tests(src: &str) -> Vec<TestOutcome> {
        let (mut module, p_diags) = parse_source(0, src);
        assert!(p_diags.is_empty(), "parse errors: {p_diags:#?}");
        let (std_methods, _) = parse_source(1, STD_COLLECTION_METHODS);
        for item in std_methods.items {
            if let rsc_parser::ast::Item::Impl(mut decl) = item {
                decl.module = match decl.target.as_str() {
                    "List" => "std/list",
                    "Map" => "std/map",
                    _ => "std/text",
                }
                .to_string();
                module.items.push(rsc_parser::ast::Item::Impl(decl));
            }
        }
        call_json_functions(&mut module);
        let (env, t_diags) = check_module(&module);
        assert!(t_diags.is_empty(), "type errors: {t_diags:#?}");
        let ir = lower_module(&module, &env);
        let compiled = compile_program(&ir);
        let mut vm = Vm::new(compiled);
        vm.run_tests()
    }

    fn run_rsx_tests_on_vm_stack(src: &'static str) -> Vec<TestOutcome> {
        on_vm_stack(move || run_rsx_tests(src))
    }

    fn first_error(outcomes: &[TestOutcome]) -> String {
        outcomes[0].error.clone().unwrap_or_default()
    }

    #[test]
    fn runaway_recursion_ends_with_a_call_depth_error() {
        let outcomes = run_rsx_tests_on_vm_stack(
            "fn depth(n: Int) -> Int { if n == 0 { 0 } else { 1 + depth(n - 1) } }\ntest \"t\" { assert_eq(depth(1000000), 1000000) }",
        );

        assert!(
            first_error(&outcomes).contains("call depth exceeded"),
            "{outcomes:?}"
        );
    }

    #[test]
    fn recursion_through_a_method_reaches_the_limit_without_overflowing() {
        let outcomes = run_rsx_tests_on_vm_stack(
            "pub struct S { pub k: Int }\nimpl S { pub fn d(self, n: Int) -> Int { if n == 0 { 0 } else { 1 + self.d(n - 1) } } }\ntest \"t\" { assert_eq(S { k: 1 }.d(1000000), 0) }",
        );

        assert!(
            first_error(&outcomes).contains("call depth exceeded"),
            "{outcomes:?}"
        );
    }

    #[test]
    fn recursion_through_a_closure_reaches_the_limit_without_overflowing() {
        let outcomes = run_rsx_tests_on_vm_stack(
            "use std/list\n\nfn depth(n: Int) -> Int { if n == 0 { 0 } else { [n].fold(0, fn(sum, x) { sum + 1 + depth(x - 1) }) } }\ntest \"t\" { assert_eq(depth(1000000), 0) }",
        );

        assert!(
            first_error(&outcomes).contains("call depth exceeded"),
            "{outcomes:?}"
        );
    }

    const RUNAWAY: &str = "fn depth(n: Int) -> Int { if n == 0 { 0 } else { 1 + depth(n - 1) } }\npub fn main() { let _ = depth(1000000) }\npub fn routes(n: Int) -> Int { depth(n) }\ntest \"t\" { assert_eq(depth(1000000), 0) }";

    /// What a caller that knows nothing about the VM gives it: the stack of
    /// an ordinary spawned thread, far too small for 1000 nested calls.
    fn on_a_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(work)
            .unwrap()
            .join()
            .unwrap()
    }

    fn compiled(src: &str) -> CompiledProgram {
        let (module, _) = parse_source(0, src);
        let (env, _) = check_module(&module);
        compile_program(&lower_module(&module, &env))
    }

    const BRANCHES: &str = "pub fn sign(n: Int) -> String {\n    if n < 0 {\n        return \"negative\"\n    }\n    \"positive\"\n}\ntest \"t\" { assert_eq(sign(1), \"positive\") }";

    fn cover_instructions(program: &CompiledProgram) -> usize {
        program
            .chunks
            .iter()
            .flat_map(|chunk| &chunk.code)
            .filter(|instr| matches!(instr, Instr::Cover { .. }))
            .count()
    }

    #[test]
    fn program_lowered_without_coverage_has_no_cover_instruction() {
        let program = compiled(BRANCHES);

        assert_eq!(
            (program.cover_points.len(), cover_instructions(&program)),
            (0, 0)
        );
    }

    #[test]
    fn program_lowered_for_coverage_records_the_statements_its_tests_ran() {
        let (module, _) = parse_source(0, BRANCHES);
        let (env, _) = check_module(&module);
        let ir = lower_module_covering(&module, &env, &HashSet::from([0]));
        let mut vm = Vm::new(compile_program(&ir));
        vm.run_tests();

        let ran: Vec<bool> = vm
            .program()
            .coverage()
            .iter()
            .map(|(_, ran)| *ran)
            .collect();
        assert_eq!(ran, [true, false, true]);
    }

    #[test]
    fn runaway_recursion_in_main_ends_with_an_error_on_a_small_stack() {
        let outcome = on_a_small_stack(|| Vm::new(compiled(RUNAWAY)).run_main());

        assert!(
            outcome.clone().unwrap_err().contains("call depth exceeded"),
            "{outcome:?}"
        );
    }

    #[test]
    fn runaway_recursion_in_a_test_ends_with_an_error_on_a_small_stack() {
        let outcomes = on_a_small_stack(|| Vm::new(compiled(RUNAWAY)).run_tests());

        assert!(
            first_error(&outcomes).contains("call depth exceeded"),
            "{outcomes:?}"
        );
    }

    #[test]
    fn runaway_recursion_in_a_called_function_ends_with_an_error_on_a_small_stack() {
        let outcome = on_a_small_stack(|| {
            Vm::new(compiled(RUNAWAY)).call_named("routes", &[Value::Int(1_000_000)])
        });

        assert!(
            outcome.clone().unwrap_err().contains("call depth exceeded"),
            "{outcome:?}"
        );
    }

    #[test]
    fn recursion_through_concurrent_tasks_reaches_the_limit() {
        let outcome = on_a_small_stack(|| {
            Vm::new(compiled(
                "fn idle() -> Int { 0 }\nfn chain(n: Int) -> Int { let pair = concurrent(chain(n + 1), idle())\n n }\npub fn main() { let _ = chain(0) }",
            ))
            .run_main()
        });

        assert!(
            outcome.clone().unwrap_err().contains("call depth exceeded"),
            "{outcome:?}"
        );
    }

    #[test]
    fn recursion_below_the_limit_completes() {
        let outcomes = run_rsx_tests_on_vm_stack(
            "fn depth(n: Int) -> Int { if n == 0 { 0 } else { 1 + depth(n - 1) } }\ntest \"t\" { assert_eq(depth(990), 990) }",
        );

        assert!(outcomes[0].passed, "{outcomes:?}");
    }

    #[test]
    fn call_depth_starts_over_after_a_test_hit_the_limit() {
        let outcomes = run_rsx_tests_on_vm_stack(
            "fn depth(n: Int) -> Int { if n == 0 { 0 } else { 1 + depth(n - 1) } }\ntest \"a\" { assert_eq(depth(1000000), 0) }\ntest \"b\" { assert_eq(depth(990), 990) }",
        );

        assert!(outcomes[1].passed, "{outcomes:?}");
    }

    #[test]
    fn executes_cow_value_semantics_spread_enums_for_comprehensions_html_and_mocks() {
        let src = r#"use std/list
use std/text


pub capability Sql {
    fn query<T>(sql: String, params: List<Int> = []) -> Result<List<T>, String>
}

pub struct DegreeRow {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
}

pub struct DegreeLabelRow {
    pub degree_id: Int,
    pub lang: String,
    pub label: String,
}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int,
    pub labels: Map<String, String>,
}

impl Degree {
    pub fn badge(self) -> String {
        "${self.code} (${self.years}y)"
    }

    pub fn extend(mut self, extra: Int) {
        self.years += extra
    }
}

pub enum OrderStatus {
    Pending,
    Paid { receipt_id: String },
}

pub fn render_degrees(degrees: List<Degree>, lang: String) -> Html {
    <ul class="grid">
        ${for d in degrees {
            let title = d.labels[lang] ?? d.labels["en"] ?? d.code
            <li data-code=${d.code}>
                <strong>${title}</strong>
                <span>${d.badge()}</span>
            </li>
        }}
    </ul>
}

pub fn load_degrees() -> Result<List<Degree>, String> !Sql {
    let rows = Sql.query<DegreeRow>("SELECT id, code, years FROM degree")?
    let label_rows = Sql.query<DegreeLabelRow>("SELECT degree_id, lang, label FROM degree_label")?
    let by_degree = label_rows.group_by(fn(r) { r.degree_id })

    let joined = for row in rows {
        if row.years < 3 { continue }
        var labels: Map<String, String> = {}
        for item in by_degree[row.id] ?? [] {
            labels[item.lang] = item.label
        }
        Degree {
            id: row.id,
            code: row.code,
            years: row.years,
            labels: labels,
        }
    }
    Ok(joined)
}

test "CoW value semantics never mutate original value" {
    let original = DegreeRow { id: 1, code: "BSC" }
    var draft = original
    draft.years = 5
    let spread_copy = DegreeRow { ...original, code: "MSC" }
    assert_eq(original.years, 3)
    assert_eq(draft.years, 5)
    assert_eq(spread_copy.code, "MSC")
    assert_eq(spread_copy.years, 3)
}

test "Decimal exact money math and flat TS discriminated union JSON" {
    let total = (0.10d + 0.20d) * 3d
    assert_eq(total, 0.90d)

    let st = OrderStatus::Paid { receipt_id: "rcpt_42" }
    assert_eq(json::encode(st), "{\"type\":\"Paid\",\"receipt_id\":\"rcpt_42\"}")
}

test "in-code SQL join, mut self, and XSS-safe <Html> rendering" {
    let degrees = mock Sql {
        query(sql, _params) => {
            if sql.contains("degree_label") {
                Ok([
                    DegreeLabelRow { degree_id: 1, lang: "en", label: "Bachelor <CS>" },
                    DegreeLabelRow { degree_id: 1, lang: "ro", label: "Licență" },
                ])
            } else {
                Ok([
                    DegreeRow { id: 1, code: "BSC" },
                    DegreeRow { id: 2, code: "CERT", years: 1 },
                ])
            }
        }
    } in {
        load_degrees()?
    }

    assert_eq(degrees.len(), 1)
    var d = degrees[0] ?? Degree { id: 0, code: "", years: 0, labels: {} }
    d.extend(1)
    assert_eq(d.badge(), "BSC (4y)")

    let html = render_degrees([d], "en").render()
    assert(html.contains("<strong>Bachelor &lt;CS&gt;</strong>"))
    assert(html.contains("<span>BSC (4y)</span>"))
}
"#;
        let outcomes = run_rsx_tests(src);
        assert_eq!(outcomes.len(), 3);
        for o in &outcomes {
            assert!(o.passed, "test `{}` failed: {:?}", o.name, o.error);
        }
    }

    #[test]
    fn executes_interfaces_and_pure_test_fakes_polymorphically() {
        let src = r#"
pub capability Http {
    fn post(url: String, body: String) -> Result<Int, String>
}

pub interface Mailer {
    fn send(self, to: String, body: Html) -> Result<String, String> !Http
}

pub struct Postmark {
    pub sender: String,
}

impl Mailer for Postmark {
    fn send(self, to: String, body: Html) -> Result<String, String> !Http {
        let code = Http.post("https://api.postmarkapp.com/email", body.render())?
        Ok("postmark:${self.sender}->${to}:${code}")
    }
}

pub struct FakeMailer {
    pub tag: String,
}

// Pure fake (0 capabilities!) satisfies effectful `Mailer` (`!Http`) cleanly!
impl Mailer for FakeMailer {
    fn send(self, to: String, body: Html) -> Result<String, String> {
        Ok("fake(${self.tag})->${to}:${body.render()}")
    }
}

pub fn welcome_user(mailer: Mailer, email: String) -> Result<String, String> !Http {
    mailer.send(email, <h1>"Welcome!"</h1>)
}

test "polymorphic interface dispatch works for both !Http impl and pure FakeMailer" {
    mock Http {
        post(_url, _body) => Ok(200)
    } in {
        let providers: List<Mailer> = [
            Postmark { sender: "noreply" },
            FakeMailer { tag: "mem" },
        ]
        let results = for p in providers {
            welcome_user(p, "alex@example.com")?
        }
        assert_eq(results[0], Some("postmark:noreply->alex@example.com:200"))
        assert_eq(results[1], Some("fake(mem)->alex@example.com:<h1>Welcome!</h1>"))
    }
}
"#;
        let outcomes = run_rsx_tests(src);
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "{:?}", outcomes[0].error);
    }

    #[test]
    fn executes_closures_higher_order_list_ops_and_parallel_concurrent() {
        let src = r#"
pub capability Http {
    fn fetch_tag(key: String) -> String
}

pub struct Player {
    pub name: String,
    pub score: Int,
}

pub fn load_both(k1: String, k2: String) -> (String, String) !Http {
    // Both 0-arg closure form AND direct auto-thunked expression form work!
    let (a, b) = concurrent(
        fn() { Http.fetch_tag(k1) },
        Http.fetch_tag(k2),
    )
    (a, b)
}

test "closures capture CoW values, higher-order List ops sort/fold/find, and concurrent fans out" {
    var factor = 10
    let scale = fn(x: Int) { x * factor }
    factor = 99 // CoW value snapshot: `scale` captured `10`, not a shared mutable reference!
    assert_eq(scale(4), 40)

    let players = [
        Player { name: "Cara", score: 30 },
        Player { name: "Ada", score: 95 },
        Player { name: "Bob", score: 60 },
    ]
    let by_score_desc = players.sort_by(fn(a, b) { b.score - a.score })
    assert_eq(by_score_desc[0]?.name, Some("Ada"))
    assert_eq(by_score_desc[2]?.name, Some("Cara"))

    let by_name = players.sort_by_key(fn(p) { p.name })
    assert_eq(by_name[0]?.name, Some("Ada"))
    assert_eq(by_name[1]?.name, Some("Bob"))

    assert(players.any(fn(p) { p.score > 90 }))
    assert(players.all(fn(p) { p.score >= 30 }))
    assert_eq(players.find(fn(p) { p.score == 60 })?.name, Some("Bob"))
    let total = players.fold(0, fn(acc, p) { acc + p.score })
    assert_eq(total, 185)

    mock Http {
        fetch_tag(k) => "val:${k}"
    } in {
        let (left, right) = load_both("alpha", "beta")
        assert_eq(left, "val:alpha")
        assert_eq(right, "val:beta")
    }
}
"#;
        let outcomes = run_rsx_tests(src);
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "{:?}", outcomes[0].error);
    }
}
