//! `std/template`: logic-less templates read when the program runs, written
//! as text or as HTML. As HTML, every value is escaped for the place it
//! stands in, the way an `<Html>` literal escapes it, and a placeholder in a
//! place no escaping makes safe (a script, an event attribute, the scheme
//! of a URL) is refused.

use std::sync::Arc;

use rsc_ir::is_url_attribute;
use rsc_vm::{
    CapabilityCallCtx, ERROR_KIND_INVALID, EnumData, HostCapabilityHandler, HtmlNode, StructVal,
    Value, escape_html, safe_url,
};

use crate::{make_ok_result, std_error_result_of_kind};

/// How deep sections may nest, so a template from outside the program
/// cannot exhaust the stack of what renders it.
const MAX_DEPTH: usize = 512;

pub fn make_template_handler() -> HostCapabilityHandler {
    Arc::new(handle_template)
}

fn handle_template(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let outcome = match ctx.method {
        "parse" => {
            let Some(Value::String(source)) = args.first() else {
                return Err("`template::parse` expects a `String`".into());
            };
            parse(source).map(|_| template_value(source))
        }
        "render_text" => {
            let source = source_arg(args)?;
            let data = args.get(1).unwrap_or(&Value::Unit);
            parse(source)
                .and_then(|template| render(&template, data, None))
                .map(|text| Value::String(Arc::new(text)))
        }
        "render_html" => {
            let source = source_arg(args)?;
            let data = args.get(1).unwrap_or(&Value::Unit);
            parse(source)
                .and_then(|template| {
                    let modes = html_modes(&template)?;
                    render(&template, data, Some(&modes))
                })
                .map(|markup| Value::Html(Arc::new(HtmlNode::Raw(markup))))
        }
        other => return Err(format!("unknown function `template::{other}`")),
    };
    Ok(match outcome {
        Ok(value) => make_ok_result(value),
        Err(message) => std_error_result_of_kind(message, ERROR_KIND_INVALID),
    })
}

fn source_arg(args: &[Value]) -> Result<&str, String> {
    match args.first() {
        Some(Value::Struct(template)) => template
            .fields
            .iter()
            .find_map(|(name, value)| match (name.as_str(), value) {
                ("source", Value::String(source)) => Some(source.as_str()),
                _ => None,
            })
            .ok_or_else(|| "`template::` functions expect a `Template`".to_string()),
        _ => Err("`template::` functions expect a `Template`".into()),
    }
}

fn template_value(source: &str) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Template".to_string(),
        fields: vec![("source".to_string(), Value::String(Arc::new(source.into())))],
    }))
}

/// Where a tag starts in the source, counted from 1.
#[derive(Debug, Clone, Copy)]
struct Position {
    line: usize,
    column: usize,
}

/// Where each line of the source starts, so a long template is not read
/// again for the line and column of every tag.
struct Lines<'a> {
    source: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn of(source: &'a str) -> Self {
        let starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Lines { source, starts }
    }

    fn index(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset) - 1
    }

    fn start(&self, offset: usize) -> usize {
        self.starts[self.index(offset)]
    }

    /// Where the line holding `offset` ends, before its line break.
    fn end(&self, offset: usize) -> usize {
        self.starts
            .get(self.index(offset) + 1)
            .map_or(self.source.len(), |next| next - 1)
    }

    fn position(&self, offset: usize) -> Position {
        let index = self.index(offset);
        Position {
            line: index + 1,
            column: self.source[self.starts[index]..offset].chars().count() + 1,
        }
    }
}

impl Position {
    fn says(self, what: impl std::fmt::Display) -> String {
        format!("line {}, column {}: {what}", self.line, self.column)
    }
}

/// A name as written in a tag: `.` is the value in scope, `a.b` the
/// field `b` of the value `a`.
#[derive(Debug, Clone, PartialEq)]
struct Name {
    written: String,
    parts: Vec<String>,
}

#[derive(Debug)]
enum Node {
    Text {
        text: String,
        at: Position,
    },
    Value {
        name: Name,
        id: usize,
        at: Position,
    },
    Section {
        name: Name,
        inverted: bool,
        body: Vec<Node>,
        at: Position,
    },
}

#[derive(Debug)]
struct Template {
    nodes: Vec<Node>,
    values: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TagKind {
    Value,
    Open,
    Inverted,
    Close,
    Comment,
}

#[derive(Debug)]
struct Tag {
    kind: TagKind,
    content: String,
    start: usize,
    end: usize,
}

fn parse(source: &str) -> Result<Template, String> {
    let lines = Lines::of(source);
    let tags = scan_tags(source, &lines)?;
    let cuts = standalone_cuts(source, &lines, &tags);

    let mut open: Vec<(Name, bool, Position, Vec<Node>)> = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    let mut values = 0;
    let mut written_to = 0;
    for (tag, (cut_start, cut_end)) in tags.iter().zip(cuts) {
        if cut_start > written_to {
            nodes.push(Node::Text {
                text: source[written_to..cut_start].to_string(),
                at: lines.position(written_to),
            });
        }
        written_to = cut_end;
        let at = lines.position(tag.start);
        match tag.kind {
            TagKind::Comment => {}
            TagKind::Value => {
                nodes.push(Node::Value {
                    name: read_name(&tag.content, at)?,
                    id: values,
                    at,
                });
                values += 1;
            }
            TagKind::Open | TagKind::Inverted => {
                let name = read_name(&tag.content, at)?;
                if open.len() == MAX_DEPTH {
                    return Err(at.says(format_args!(
                        "sections are nested more than {MAX_DEPTH} deep"
                    )));
                }
                let outer = std::mem::take(&mut nodes);
                open.push((name, tag.kind == TagKind::Inverted, at, outer));
            }
            TagKind::Close => {
                let name = read_name(&tag.content, at)?;
                let Some((opened, inverted, opened_at, outer)) = open.pop() else {
                    return Err(at.says(format_args!(
                        "`{{{{/{}}}}}` closes a section that was not opened",
                        name.written
                    )));
                };
                if opened != name {
                    return Err(at.says(format_args!(
                        "`{{{{/{}}}}}` closes `{{{{{}{}}}}}`, opened at line {}, column {}; close it with `{{{{/{}}}}}`",
                        name.written,
                        if inverted { '^' } else { '#' },
                        opened.written,
                        opened_at.line,
                        opened_at.column,
                        opened.written
                    )));
                }
                let body = std::mem::replace(&mut nodes, outer);
                nodes.push(Node::Section {
                    name: opened,
                    inverted,
                    body,
                    at: opened_at,
                });
            }
        }
    }
    if let Some((name, inverted, at, _)) = open.pop() {
        return Err(at.says(format_args!(
            "`{{{{{}{}}}}}` is not closed; close it with `{{{{/{}}}}}`",
            if inverted { '^' } else { '#' },
            name.written,
            name.written
        )));
    }
    if written_to < source.len() {
        nodes.push(Node::Text {
            text: source[written_to..].to_string(),
            at: lines.position(written_to),
        });
    }
    Ok(Template { nodes, values })
}

fn scan_tags(source: &str, lines: &Lines<'_>) -> Result<Vec<Tag>, String> {
    let mut tags = Vec::new();
    let mut from = 0;
    while let Some(found) = source[from..].find("{{") {
        let start = from + found;
        let at = lines.position(start);
        let inner_start = start + 2;
        let Some(close) = source[inner_start..].find("}}") else {
            return Err(at.says("`{{` is not closed with `}}`"));
        };
        let inner = &source[inner_start..inner_start + close];
        let end = inner_start + close + 2;
        let (kind, content) = match inner.chars().next() {
            Some('#') => (TagKind::Open, &inner[1..]),
            Some('^') => (TagKind::Inverted, &inner[1..]),
            Some('/') => (TagKind::Close, &inner[1..]),
            Some('!') => (TagKind::Comment, &inner[1..]),
            Some('{' | '&') => {
                return Err(at.says(
                    "a template writes every value escaped as text; pass markup as an `Html` value to `{{name}}`",
                ));
            }
            Some('>') => {
                return Err(at.says(
                    "a template has no partials; render the part on its own and pass it as a value",
                ));
            }
            Some('=') => return Err(at.says("a template keeps `{{` and `}}` as its delimiters")),
            _ => (TagKind::Value, inner),
        };
        tags.push(Tag {
            kind,
            content: content.trim().to_string(),
            start,
            end,
        });
        from = end;
    }
    Ok(tags)
}

/// What each tag takes out of the source: the tag itself, or, for a section
/// tag or a comment alone on its line, the whole line with its line break.
fn standalone_cuts(source: &str, lines: &Lines<'_>, tags: &[Tag]) -> Vec<(usize, usize)> {
    let blank = |text: &str| text.chars().all(|c| c == ' ' || c == '\t' || c == '\r');
    tags.iter()
        .enumerate()
        .map(|(index, tag)| {
            let line_start = lines.start(tag.start);
            let line_end = lines.end(tag.end);
            let alone = tag.kind != TagKind::Value
                && blank(&source[line_start..tag.start])
                && blank(&source[tag.end..line_end])
                && index
                    .checked_sub(1)
                    .is_none_or(|before| tags[before].end <= line_start)
                && tags
                    .get(index + 1)
                    .is_none_or(|after| after.start > line_end);
            if alone {
                (line_start, (line_end + 1).min(source.len()))
            } else {
                (tag.start, tag.end)
            }
        })
        .collect()
}

fn read_name(content: &str, at: Position) -> Result<Name, String> {
    if content == "." {
        return Ok(Name {
            written: ".".into(),
            parts: Vec::new(),
        });
    }
    let parts: Vec<String> = content.split('.').map(str::to_string).collect();
    let fits =
        |part: &String| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_');
    if !parts.iter().all(fits) {
        return Err(at.says(format_args!(
            "`{content}` is not a name; write a field as `name` or `a.b`, the value in scope as `.`"
        )));
    }
    Ok(Name {
        written: content.to_string(),
        parts,
    })
}

/// How a value is written: as it is (text), or escaped for HTML text, a
/// quoted attribute value, or the start of a URL attribute.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Text,
    Attribute,
    Url,
}

fn render(template: &Template, data: &Value, modes: Option<&[Mode]>) -> Result<String, String> {
    let mut out = String::new();
    let mut scope = vec![data.clone()];
    render_nodes(&template.nodes, &mut scope, modes, &mut out)?;
    Ok(out)
}

fn render_nodes(
    nodes: &[Node],
    scope: &mut Vec<Value>,
    modes: Option<&[Mode]>,
    out: &mut String,
) -> Result<(), String> {
    for node in nodes {
        match node {
            Node::Text { text, .. } => out.push_str(text),
            Node::Value { name, id, at } => {
                let value = look_up(scope, name, *at)?;
                write_value(&value, name, *at, modes.map(|modes| modes[*id]), out)?;
            }
            Node::Section {
                name,
                inverted,
                body,
                at,
            } => {
                let value = look_up(scope, name, *at)?;
                let runs: Vec<Option<Value>> = match &value {
                    Value::List(items) if *inverted => vec![None; usize::from(items.is_empty())],
                    Value::List(items) => items.iter().cloned().map(Some).collect(),
                    Value::Bool(true) => vec![None; usize::from(!inverted)],
                    Value::Bool(false) => vec![None; usize::from(*inverted)],
                    Value::Option(None) => vec![None; usize::from(*inverted)],
                    Value::Option(Some(_)) if *inverted => Vec::new(),
                    Value::Option(Some(inner)) => vec![Some((**inner).clone())],
                    other => {
                        return Err(at.says(format_args!(
                            "`{}` is {}; a section goes over a `List`, a `Bool` or an optional",
                            name.written,
                            kind_of(other)
                        )));
                    }
                };
                for run in runs {
                    let pushed = run.is_some();
                    if let Some(value) = run {
                        scope.push(value);
                    }
                    let rendered = render_nodes(body, scope, modes, out);
                    if pushed {
                        scope.pop();
                    }
                    rendered?;
                }
            }
        }
    }
    Ok(())
}

fn look_up(scope: &[Value], name: &Name, at: Position) -> Result<Value, String> {
    let Some((first, rest)) = name.parts.split_first() else {
        return Ok(scope.last().cloned().unwrap_or(Value::Unit));
    };
    let mut value = scope
        .iter()
        .rev()
        .find_map(|value| field(value, first))
        .ok_or_else(|| {
            at.says(format_args!(
                "the data has no value named `{first}` for `{{{{{}}}}}`",
                name.written
            ))
        })?;
    let mut path = first.clone();
    for part in rest {
        value = field(&value, part).ok_or_else(|| {
            at.says(format_args!(
                "`{path}` has no value named `{part}` for `{{{{{}}}}}`",
                name.written
            ))
        })?;
        path.push('.');
        path.push_str(part);
    }
    Ok(value)
}

/// The field `name` of a struct, or the entry `name` of a `Map` with
/// `String` keys; a present optional is looked into.
fn field(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Option(Some(inner)) => field(inner, name),
        Value::Struct(fields) => fields
            .fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.clone()),
        Value::Map(entries) => entries
            .get(&Value::String(Arc::new(name.to_string())))
            .cloned(),
        _ => None,
    }
}

fn write_value(
    value: &Value,
    name: &Name,
    at: Position,
    mode: Option<Mode>,
    out: &mut String,
) -> Result<(), String> {
    match value {
        Value::Unit | Value::Option(None) => Ok(()),
        Value::Option(Some(inner)) => write_value(inner, name, at, mode, out),
        Value::Html(markup) if mode == Some(Mode::Text) => {
            out.push_str(&markup.render());
            Ok(())
        }
        Value::List(_) => Err(at.says(format_args!(
            "`{0}` is a `List`; write its elements with `{{{{#{0}}}}}{{{{.}}}}{{{{/{0}}}}}`",
            name.written
        ))),
        Value::Struct(_) | Value::Map(_) => Err(at.says(format_args!(
            "`{}` is {}; write one of its values with `{{{{{}}}}}`",
            name.written,
            kind_of(value),
            if name.parts.is_empty() {
                "name".to_string()
            } else {
                format!("{}.name", name.written)
            }
        ))),
        Value::Enum(variant) if !matches!(variant.data, EnumData::Unit) => {
            Err(cannot_write(value, name, at))
        }
        Value::Tuple(_) | Value::Bytes(_) | Value::Result { .. } | Value::Closure(_) => {
            Err(cannot_write(value, name, at))
        }
        other => {
            let text = other.to_string();
            match mode {
                None => out.push_str(&text),
                Some(Mode::Text | Mode::Attribute) => out.push_str(&escape_html(&text)),
                Some(Mode::Url) => out.push_str(&escape_html(&safe_url(text))),
            }
            Ok(())
        }
    }
}

fn cannot_write(value: &Value, name: &Name, at: Position) -> String {
    at.says(format_args!(
        "`{}` is {}, which a template does not write; pass its text",
        name.written,
        kind_of(value)
    ))
}

fn kind_of(value: &Value) -> String {
    match value {
        Value::Unit => "`()`".into(),
        Value::Bool(_) => "a `Bool`".into(),
        Value::Int(_) => "an `Int`".into(),
        Value::Float(_) => "a `Float`".into(),
        Value::Decimal(_) => "a `Decimal`".into(),
        Value::BigInt(_) => "a `BigInt`".into(),
        Value::String(_) => "a `String`".into(),
        Value::Bytes(_) => "`Bytes`".into(),
        Value::DateTime(_) => "a `DateTime`".into(),
        Value::Duration(_) => "a `Duration`".into(),
        Value::Date(_) => "a `Date`".into(),
        Value::Zone(_) => "a `Zone`".into(),
        Value::Html(_) => "`Html`".into(),
        Value::Tuple(_) => "a tuple".into(),
        Value::List(_) => "a `List`".into(),
        Value::Map(_) => "a `Map`".into(),
        Value::Option(_) => "an optional".into(),
        Value::Result { .. } => "a `Result`".into(),
        Value::Struct(fields) => format!("the struct `{}`", short_name(&fields.name)),
        Value::Enum(variant) => format!("the enum `{}`", short_name(&variant.enum_name)),
        Value::Closure(_) => "a function".into(),
        Value::Lazy(field) if field.is_text() => "a `String`".into(),
        Value::Lazy(_) => "`Bytes`".into(),
    }
}

fn short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// Where in an HTML document the text written so far ends, as far as
/// escaping a value placed there is concerned.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    Text,
    TagOpen,
    TagName {
        name: String,
        end: bool,
    },
    InTag {
        raw: Option<String>,
    },
    AttributeName {
        raw: Option<String>,
        name: String,
    },
    AfterAttributeName {
        raw: Option<String>,
        name: String,
    },
    BeforeValue {
        raw: Option<String>,
        name: String,
    },
    Value {
        raw: Option<String>,
        quote: Option<char>,
        kind: AttributeKind,
    },
    Declaration {
        dashes: u8,
    },
    Comment {
        dashes: u8,
    },
    Bogus,
    RawText {
        tag: String,
        matched: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum AttributeKind {
    Plain,
    Code,
    Url(UrlPart),
}

/// How far a URL attribute value is: nothing but spaces yet, inside text
/// that could still be a scheme, after a value that could, or past the
/// point where the scheme is settled (a `:`, `/`, `?` or `#`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum UrlPart {
    Start,
    Scheme,
    AfterValue,
    Settled,
}

fn attribute_kind(name: &str) -> AttributeKind {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("on") || lower == "style" {
        AttributeKind::Code
    } else if is_url_attribute(&lower) {
        AttributeKind::Url(UrlPart::Start)
    } else {
        AttributeKind::Plain
    }
}

/// How each value of the template is escaped when it is written as HTML,
/// by its number; or why a value or a section stands where none may.
fn html_modes(template: &Template) -> Result<Vec<Mode>, String> {
    let mut modes = vec![Mode::Text; template.values];
    let mut place = Place::Text;
    check_nodes(&template.nodes, &mut place, &mut modes)?;
    Ok(modes)
}

fn check_nodes(nodes: &[Node], place: &mut Place, modes: &mut [Mode]) -> Result<(), String> {
    for node in nodes {
        match node {
            Node::Text { text, at } => {
                for c in text.chars() {
                    step(place, c).map_err(|message| at.says(message))?;
                }
            }
            Node::Value { name, id, at } => {
                modes[*id] = mode_at(place).map_err(|why| {
                    at.says(format_args!("`{{{{{}}}}}` stands {why}", name.written))
                })?;
            }
            Node::Section {
                name,
                inverted,
                body,
                at,
            } => {
                let before = place.clone();
                check_nodes(body, place, modes)?;
                if *place != before {
                    return Err(at.says(format_args!(
                        "`{{{{{}{}}}}}` ends elsewhere in the HTML than it starts; close every tag, quote and comment it opens inside it",
                        if *inverted { '^' } else { '#' },
                        name.written
                    )));
                }
            }
        }
    }
    Ok(())
}

fn mode_at(place: &mut Place) -> Result<Mode, String> {
    match place {
        Place::Text => Ok(Mode::Text),
        Place::Value {
            quote: Some(_),
            kind,
            ..
        } => match kind {
            AttributeKind::Plain => Ok(Mode::Attribute),
            AttributeKind::Url(UrlPart::Settled) => Ok(Mode::Attribute),
            AttributeKind::Url(part @ UrlPart::Start) => {
                *part = UrlPart::AfterValue;
                Ok(Mode::Url)
            }
            AttributeKind::Url(UrlPart::Scheme | UrlPart::AfterValue) => Err(
                "in the scheme of a URL; put a `/`, `?`, `#` or a scheme with its `:` before it"
                    .into(),
            ),
            AttributeKind::Code => {
                Err("in an `on...` or `style` attribute, where escaping cannot make it safe".into())
            }
        },
        Place::Value { quote: None, .. } | Place::BeforeValue { .. } => {
            Err("in an attribute value without quotes; put the value in `\"...\"`".into())
        }
        Place::RawText { tag, .. } => Err(format!(
            "inside `<{tag}>`, where escaping cannot make it safe"
        )),
        Place::Declaration { .. } | Place::Comment { .. } | Place::Bogus => {
            Err("inside an HTML comment".into())
        }
        Place::TagOpen
        | Place::TagName { .. }
        | Place::InTag { .. }
        | Place::AttributeName { .. }
        | Place::AfterAttributeName { .. } => {
            Err("inside a tag; put it in a quoted attribute value or between tags".into())
        }
    }
}

/// The place after one more character of the template's own text.
fn step(place: &mut Place, c: char) -> Result<(), String> {
    let space = c.is_ascii_whitespace();
    let next = match std::mem::replace(place, Place::Text) {
        Place::Text => {
            if c == '<' {
                Place::TagOpen
            } else {
                Place::Text
            }
        }
        Place::TagOpen => match c {
            '/' => Place::TagName {
                name: String::new(),
                end: true,
            },
            '!' => Place::Declaration { dashes: 0 },
            '<' => Place::TagOpen,
            c if c.is_ascii_alphabetic() => Place::TagName {
                name: c.to_string(),
                end: false,
            },
            _ => Place::Text,
        },
        Place::TagName { mut name, end } => {
            let raw = (!end && matches!(name.to_ascii_lowercase().as_str(), "script" | "style"))
                .then(|| name.to_ascii_lowercase());
            match c {
                '>' => content_of(raw),
                '/' => Place::InTag { raw },
                _ if space => Place::InTag { raw },
                c => {
                    name.push(c);
                    Place::TagName { name, end }
                }
            }
        }
        Place::InTag { raw } => match c {
            '>' => content_of(raw),
            '/' => Place::InTag { raw },
            _ if space => Place::InTag { raw },
            c => Place::AttributeName {
                raw,
                name: c.to_string(),
            },
        },
        Place::AttributeName { raw, mut name } => match c {
            '>' => content_of(raw),
            '=' => Place::BeforeValue { raw, name },
            '/' => Place::InTag { raw },
            _ if space => Place::AfterAttributeName { raw, name },
            c => {
                name.push(c);
                Place::AttributeName { raw, name }
            }
        },
        Place::AfterAttributeName { raw, name } => match c {
            '>' => content_of(raw),
            '=' => Place::BeforeValue { raw, name },
            '/' => Place::InTag { raw },
            _ if space => Place::AfterAttributeName { raw, name },
            c => Place::AttributeName {
                raw,
                name: c.to_string(),
            },
        },
        Place::BeforeValue { raw, name } => match c {
            '>' => content_of(raw),
            '"' | '\'' => Place::Value {
                raw,
                quote: Some(c),
                kind: attribute_kind(&name),
            },
            _ if space => Place::BeforeValue { raw, name },
            c => {
                let mut kind = attribute_kind(&name);
                step_url(&mut kind, c)?;
                Place::Value {
                    raw,
                    quote: None,
                    kind,
                }
            }
        },
        Place::Value {
            raw,
            quote,
            mut kind,
        } => match quote {
            Some(quote) if c == quote => Place::InTag { raw },
            None if c == '>' => content_of(raw),
            None if space => Place::InTag { raw },
            _ => {
                step_url(&mut kind, c)?;
                Place::Value { raw, quote, kind }
            }
        },
        Place::Declaration { dashes } => match (c, dashes) {
            ('-', 0) => Place::Declaration { dashes: 1 },
            ('-', _) => Place::Comment { dashes: 0 },
            ('>', _) => Place::Text,
            _ => Place::Bogus,
        },
        Place::Comment { dashes } => match c {
            '-' => Place::Comment {
                dashes: (dashes + 1).min(2),
            },
            '>' if dashes >= 2 => Place::Text,
            _ => Place::Comment { dashes: 0 },
        },
        Place::Bogus => {
            if c == '>' {
                Place::Text
            } else {
                Place::Bogus
            }
        }
        Place::RawText { tag, matched } => {
            let closing: Vec<char> = format!("</{tag}").chars().collect();
            if matched == closing.len() && (space || c == '/' || c == '>') {
                if c == '>' {
                    Place::Text
                } else {
                    Place::InTag { raw: None }
                }
            } else if matched < closing.len() && c.eq_ignore_ascii_case(&closing[matched]) {
                Place::RawText {
                    tag,
                    matched: matched + 1,
                }
            } else {
                Place::RawText {
                    matched: usize::from(c == '<'),
                    tag,
                }
            }
        }
    };
    *place = next;
    Ok(())
}

fn content_of(raw: Option<String>) -> Place {
    match raw {
        Some(tag) => Place::RawText { tag, matched: 0 },
        None => Place::Text,
    }
}

fn step_url(kind: &mut AttributeKind, c: char) -> Result<(), String> {
    let AttributeKind::Url(part) = kind else {
        return Ok(());
    };
    *part = match (*part, c) {
        (UrlPart::AfterValue, ':') => {
            return Err(
                "a `:` right after a value in a URL could make the value its scheme".into(),
            );
        }
        (_, ':' | '/' | '?' | '#') => UrlPart::Settled,
        (UrlPart::Start, c) if c.is_whitespace() => UrlPart::Start,
        (UrlPart::Start, _) => UrlPart::Scheme,
        (part, _) => part,
    };
    Ok(())
}
