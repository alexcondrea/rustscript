//! `std/xml`: XML documents read into a tree of elements or into a type,
//! and written back. A `<!DOCTYPE ...>` is refused: its entities are the
//! way to external files (XXE) and to entity expansion without end.

use std::sync::Arc;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use rsc_ir::Ty;
use rsc_vm::{
    CapabilityCallCtx, CompiledProgram, ERROR_KIND_INVALID, EnumData, EnumVal, FieldDefaults,
    HostCapabilityHandler, MapEntries, StructVal, Value,
};

use crate::json::json_value_to_rsc;
use crate::{make_ok_result, std_error_result_of_kind};

/// How deep elements may nest, so a hostile document cannot exhaust the
/// stack of what reads the tree.
const MAX_DEPTH: usize = 512;

pub fn make_xml_handler() -> HostCapabilityHandler {
    Arc::new(handle_xml)
}

fn handle_xml(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`xml::{}` expects a `String`", ctx.method)),
    };
    match ctx.method {
        "parse" => Ok(match parse(text(0)?) {
            Ok(root) => make_ok_result(element_value(&root)),
            Err(message) => invalid(message),
        }),
        "build" => {
            let root = element_of_value(args.first().unwrap_or(&Value::Unit))?;
            let mut out = String::new();
            write_element(&root, &mut out)?;
            Ok(string(out))
        }
        "decode" => {
            let Some(ty) = ctx.type_arg else {
                return Err("`xml::decode` needs the type it reads the text into".into());
            };
            let decoded = parse(text(0)?).and_then(|root| {
                let shaped = shape_element(&root, ty, ctx.program, ctx.field_defaults);
                json_value_to_rsc(&shaped, ty, ctx.program, ctx.field_defaults)
            });
            Ok(match decoded {
                Ok(value) => make_ok_result(value),
                Err(message) => invalid(message),
            })
        }
        "encode" => {
            let root = text(1)?;
            let element = element_of_typed(root, args.first().unwrap_or(&Value::Unit))?;
            let mut out = String::new();
            write_element(&element, &mut out)?;
            Ok(string(out))
        }
        other => Err(format!("unknown function `xml::{other}`")),
    }
}

/// An element of a document while it is read or written.
#[derive(Debug, Default)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

#[derive(Debug)]
enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    /// The text of the element's own text children, joined.
    fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|child| match child {
                Node::Text(text) => Some(text.as_str()),
                Node::Element(_) => None,
            })
            .collect()
    }

    fn elements_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter_map(move |child| match child {
            Node::Element(element) if element.name == name => Some(element),
            _ => None,
        })
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.children.last_mut() {
            Some(Node::Text(last)) => last.push_str(text),
            _ => self.children.push(Node::Text(text.to_string())),
        }
    }
}

/// The root element of `text`, or what is wrong with it and on which line.
fn parse(text: &str) -> Result<Element, String> {
    let mut reader = Reader::from_str(text);
    let line_of = |position: u64| {
        let end = usize::try_from(position)
            .unwrap_or(text.len())
            .min(text.len());
        text.as_bytes()[..end]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
            + 1
    };
    let mut open: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("line {}: {error}", line_of(reader.error_position())))?;
        let at = || format!("line {}", line_of(reader.buffer_position()));
        match event {
            Event::Start(start) => {
                if root.is_some() {
                    return Err(format!("{}: a document has one root element", at()));
                }
                if open.len() >= MAX_DEPTH {
                    return Err(format!(
                        "{}: elements are nested more than {MAX_DEPTH} deep",
                        at()
                    ));
                }
                open.push(start_element(&start).map_err(|error| format!("{}: {error}", at()))?);
            }
            Event::Empty(start) => {
                let element =
                    start_element(&start).map_err(|error| format!("{}: {error}", at()))?;
                close(element, &mut open, &mut root, &at)?;
            }
            Event::End(_) => {
                let Some(element) = open.pop() else {
                    return Err(format!("{}: an end tag without its start tag", at()));
                };
                close(element, &mut open, &mut root, &at)?;
            }
            Event::Text(content) => {
                let content = content
                    .xml10_content()
                    .map_err(|error| format!("{}: {error}", at()))?;
                add_text(&content, &mut open, &at)?;
            }
            Event::CData(content) => {
                let content = content
                    .xml10_content()
                    .map_err(|error| format!("{}: {error}", at()))?;
                add_text(&content, &mut open, &at)?;
            }
            Event::GeneralRef(reference) => {
                let resolved = if reference.is_char_ref() {
                    reference
                        .resolve_char_ref()
                        .ok()
                        .flatten()
                        .map(String::from)
                } else {
                    reference.decode().ok().and_then(|name| {
                        quick_xml::escape::resolve_predefined_entity(&name).map(String::from)
                    })
                };
                let Some(resolved) = resolved else {
                    let name = reference
                        .decode()
                        .map(|name| name.into_owned())
                        .unwrap_or_default();
                    return Err(format!(
                        "{}: `&{name};` is not a character reference or one of `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`",
                        at()
                    ));
                };
                add_text(&resolved, &mut open, &at)?;
            }
            Event::DocType(_) => {
                return Err(format!(
                    "{}: a `<!DOCTYPE ...>` is not read: its entities could read files or grow without end",
                    at()
                ));
            }
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
            Event::Eof => break,
        }
    }
    if let Some(unclosed) = open.last() {
        return Err(format!("`<{}>` is not closed", unclosed.name));
    }
    root.ok_or_else(|| "the text has no root element".to_string())
}

fn start_element(start: &BytesStart<'_>) -> Result<Element, String> {
    let name = String::from_utf8_lossy(start.name().as_ref()).into_owned();
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let key = String::from_utf8_lossy(attribute.key.as_ref()).into_owned();
        let value = attribute
            .unescape_value()
            .map_err(|error| error.to_string())?
            .into_owned();
        attributes.push((key, value));
    }
    Ok(Element {
        name,
        attributes,
        children: Vec::new(),
    })
}

fn close(
    element: Element,
    open: &mut [Element],
    root: &mut Option<Element>,
    at: &dyn Fn() -> String,
) -> Result<(), String> {
    match open.last_mut() {
        Some(parent) => parent.children.push(Node::Element(element)),
        None if root.is_none() => *root = Some(element),
        None => return Err(format!("{}: a document has one root element", at())),
    }
    Ok(())
}

fn add_text(text: &str, open: &mut [Element], at: &dyn Fn() -> String) -> Result<(), String> {
    match open.last_mut() {
        Some(element) => element.push_text(text),
        None if text.trim().is_empty() => {}
        None => return Err(format!("{}: text outside the root element", at())),
    }
    Ok(())
}

fn element_value(element: &Element) -> Value {
    let attributes: MapEntries = element
        .attributes
        .iter()
        .map(|(key, value)| (string(key.clone()), string(value.clone())))
        .collect();
    let children = element
        .children
        .iter()
        .map(|child| {
            let (variant, data) = match child {
                Node::Element(inner) => ("Element", element_value(inner)),
                Node::Text(text) => ("Text", string(text.clone())),
            };
            Value::Enum(Arc::new(EnumVal {
                enum_name: "XmlNode".to_string(),
                variant: variant.to_string(),
                data: EnumData::Tuple(vec![data]),
            }))
        })
        .collect();
    Value::Struct(Arc::new(StructVal {
        name: "XmlElement".to_string(),
        fields: vec![
            ("name".to_string(), string(element.name.clone())),
            ("attributes".to_string(), Value::Map(Arc::new(attributes))),
            ("children".to_string(), Value::List(Arc::new(children))),
        ],
    }))
}

fn field<'a>(value: &'a StructVal, name: &str) -> Option<&'a Value> {
    value
        .fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)
}

/// The `XmlElement` value as an element to write.
fn element_of_value(value: &Value) -> Result<Element, String> {
    let Value::Struct(element) = value else {
        return Err("`xml::build` expects an `XmlElement`".into());
    };
    let name = match field(element, "name") {
        Some(Value::String(name)) => name.to_string(),
        _ => return Err("`xml::build` expects an `XmlElement`".into()),
    };
    let attributes = match field(element, "attributes") {
        Some(Value::Map(entries)) => entries
            .iter()
            .filter_map(|(key, value)| match (key, value) {
                (Value::String(key), Value::String(value)) => {
                    Some((key.to_string(), value.to_string()))
                }
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut children = Vec::new();
    if let Some(Value::List(nodes)) = field(element, "children") {
        for node in nodes.iter() {
            let Value::Enum(node) = node else {
                continue;
            };
            match (&node.variant[..], &node.data) {
                ("Element", EnumData::Tuple(inner)) if inner.len() == 1 => {
                    children.push(Node::Element(element_of_value(&inner[0])?));
                }
                ("Text", EnumData::Tuple(inner)) => {
                    if let Some(Value::String(text)) = inner.first() {
                        children.push(Node::Text(text.to_string()));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(Element {
        name,
        attributes,
        children,
    })
}

/// A name XML allows for an element or an attribute.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_' || first == ':')
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '-' | '.'))
}

fn write_element(element: &Element, out: &mut String) -> Result<(), String> {
    if !is_name(&element.name) {
        return Err(format!(
            "`{}` is not an XML name: a name starts with a letter or `_` and holds letters, digits, `_`, `-`, `.` and `:`",
            element.name
        ));
    }
    out.push('<');
    out.push_str(&element.name);
    for (key, value) in &element.attributes {
        if !is_name(key) {
            return Err(format!(
                "`{key}` is not an XML name: a name starts with a letter or `_` and holds letters, digits, `_`, `-`, `.` and `:`"
            ));
        }
        out.push(' ');
        out.push_str(key);
        out.push_str("=\"");
        out.push_str(&escape(value, true));
        out.push('"');
    }
    if element.children.is_empty() {
        out.push_str("/>");
        return Ok(());
    }
    out.push('>');
    for child in &element.children {
        match child {
            Node::Element(inner) => write_element(inner, out)?,
            Node::Text(text) => out.push_str(&escape(text, false)),
        }
    }
    out.push_str("</");
    out.push_str(&element.name);
    out.push('>');
    Ok(())
}

/// The text with `&`, `<`, `>` and `"` escaped, and `\r` as a reference so
/// reading does not turn it into `\n`; in an attribute value a line break
/// and a tab too, which reading would turn into spaces.
fn escape(text: &str, in_attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\n' if in_attribute => out.push_str("&#10;"),
            '\t' if in_attribute => out.push_str("&#9;"),
            other => out.push(other),
        }
    }
    out
}

/// The JSON a decoder of `ty` reads, made from the element: what JSON
/// writes as a number or a list, XML writes as text and repeated elements.
fn shape_element(
    element: &Element,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> serde_json::Value {
    match ty {
        Ty::Option(inner) => shape_element(element, inner, program, defaults),
        Ty::Struct { name, .. } => match program.structs.get(name) {
            Some(def) => {
                let mut object = serde_json::Map::new();
                for field in &def.fields {
                    let shaped = if let Some(value) = element.attribute(&field.name) {
                        Some(shape_text(value, &field.ty))
                    } else if let Ty::List(item) = &field.ty {
                        let items: Vec<serde_json::Value> = element
                            .elements_named(&field.name)
                            .map(|child| shape_element(child, item, program, defaults))
                            .collect();
                        let declared = defaults.contains_key(&(name.clone(), field.name.clone()));
                        (!items.is_empty() || !declared).then_some(serde_json::Value::Array(items))
                    } else if let Some(child) = element.elements_named(&field.name).next() {
                        Some(shape_element(child, &field.ty, program, defaults))
                    } else if field.name == "text" {
                        Some(shape_text(&element.text(), &field.ty))
                    } else {
                        None
                    };
                    if let Some(shaped) = shaped {
                        object.insert(field.name.clone(), shaped);
                    }
                }
                serde_json::Value::Object(object)
            }
            None => serde_json::Value::Null,
        },
        Ty::List(item) => serde_json::Value::Array(
            element
                .children
                .iter()
                .filter_map(|child| match child {
                    Node::Element(inner) => Some(shape_element(inner, item, program, defaults)),
                    Node::Text(_) => None,
                })
                .collect(),
        ),
        Ty::Map(_, value) => serde_json::Value::Object(
            element
                .children
                .iter()
                .filter_map(|child| match child {
                    Node::Element(inner) => Some((
                        inner.name.clone(),
                        shape_element(inner, value, program, defaults),
                    )),
                    Node::Text(_) => None,
                })
                .collect(),
        ),
        other => shape_text(&element.text(), other),
    }
}

/// The JSON of a text where `ty` expects a number or a `Bool`; any other
/// text stays a JSON string, which the decoder reads or names as wrong.
fn shape_text(text: &str, ty: &Ty) -> serde_json::Value {
    let trimmed = text.trim();
    match ty {
        Ty::Option(inner) => shape_text(text, inner),
        Ty::Int => trimmed
            .parse::<i64>()
            .map(serde_json::Value::from)
            .unwrap_or_else(|_| serde_json::Value::String(text.to_string())),
        Ty::Float => trimmed
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(text.to_string())),
        Ty::Bool => match trimmed {
            "true" | "1" => serde_json::Value::Bool(true),
            "false" | "0" => serde_json::Value::Bool(false),
            _ => serde_json::Value::String(text.to_string()),
        },
        Ty::Decimal | Ty::BigInt | Ty::DateTime | Ty::Date | Ty::Duration | Ty::Zone => {
            serde_json::Value::String(trimmed.to_string())
        }
        Ty::Enum { .. } => serde_json::Value::String(trimmed.to_string()),
        _ => serde_json::Value::String(text.to_string()),
    }
}

/// The value as the element `name`, its fields as child elements.
fn element_of_typed(name: &str, value: &Value) -> Result<Element, String> {
    let mut element = Element {
        name: name.to_string(),
        ..Element::default()
    };
    match value {
        Value::Option(None) => {}
        Value::Option(Some(inner)) => return element_of_typed(name, inner),
        Value::Struct(fields) => {
            for (field, value) in &fields.fields {
                if field == "text" && scalar_text(value).is_some() {
                    element.push_text(&scalar_text(value).unwrap_or_default());
                    continue;
                }
                add_typed_children(&mut element, field, value)?;
            }
        }
        Value::Map(entries) => {
            for (key, value) in entries.iter() {
                let Value::String(key) = key else {
                    return Err("`xml::encode` writes a map whose keys are `String`".into());
                };
                add_typed_children(&mut element, key, value)?;
            }
        }
        Value::List(items) => {
            for item in items.iter() {
                element
                    .children
                    .push(Node::Element(element_of_typed("item", item)?));
            }
        }
        other => match scalar_text(other) {
            Some(text) => element.push_text(&text),
            None => {
                return Err(format!(
                    "`xml::encode` cannot write {} as XML",
                    other.debug_str()
                ));
            }
        },
    }
    Ok(element)
}

fn add_typed_children(element: &mut Element, name: &str, value: &Value) -> Result<(), String> {
    match value {
        Value::Option(None) => {}
        Value::List(items) => {
            for item in items.iter() {
                element
                    .children
                    .push(Node::Element(element_of_typed(name, item)?));
            }
        }
        other => element
            .children
            .push(Node::Element(element_of_typed(name, other)?)),
    }
    Ok(())
}

/// The text of a value that XML holds as text: a number, a `Bool`, text,
/// a date or an enum without data.
fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::Option(Some(inner)) => scalar_text(inner),
        Value::Enum(variant) if matches!(variant.data, EnumData::Unit) => {
            Some(variant.variant.clone())
        }
        Value::Struct(_)
        | Value::Map(_)
        | Value::List(_)
        | Value::Tuple(_)
        | Value::Enum(_)
        | Value::Option(None)
        | Value::Result { .. }
        | Value::Closure(_)
        | Value::Bytes(_)
        | Value::Unit => None,
        Value::String(text) => Some(text.to_string()),
        other => {
            let json = other.to_json(&Default::default()).ok()?;
            Some(match serde_json::from_str::<serde_json::Value>(&json) {
                Ok(serde_json::Value::String(text)) => text,
                _ => json,
            })
        }
    }
}

fn invalid(message: String) -> Value {
    std_error_result_of_kind(message, ERROR_KIND_INVALID)
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}
