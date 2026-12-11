//! `std/encoding`: CSV tables (RFC 4180), PEM blocks (RFC 7468) and DER
//! values (X.690) read and written back.

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, MapEntries, StructVal, Value};

pub fn make_encoding_handler() -> HostCapabilityHandler {
    Arc::new(handle_encoding)
}

fn handle_encoding(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let wrong = || format!("`encoding::{}` got arguments of the wrong type", ctx.method);
    match ctx.method {
        "parse_csv" => {
            let (Some(Value::String(text)), separator) = (args.first(), separator(args.get(1)))
            else {
                return Err(wrong());
            };
            Ok(result(parse_csv(text, separator).map(|rows| {
                list(
                    rows.into_iter()
                        .map(|row| list(row.into_iter().map(string).collect()))
                        .collect(),
                )
            })))
        }
        "build_csv" => {
            let Some(Value::List(rows)) = args.first() else {
                return Err(wrong());
            };
            Ok(string(build_csv(rows, separator(args.get(1)))))
        }
        "build_table" => {
            let (Some(Value::List(rows)), Some(Value::Int(gap)), Some(Value::List(right))) =
                (args.first(), args.get(1), args.get(2))
            else {
                return Err(wrong());
            };
            let right: Vec<usize> = right
                .iter()
                .filter_map(|column| match column {
                    Value::Int(column) => usize::try_from(*column).ok(),
                    _ => None,
                })
                .collect();
            let rows: Vec<Vec<&str>> = rows
                .iter()
                .map(|row| match row {
                    Value::List(cells) => cells
                        .iter()
                        .map(|cell| match cell {
                            Value::String(text) => text.as_str(),
                            _ => "",
                        })
                        .collect(),
                    _ => Vec::new(),
                })
                .collect();
            Ok(string(build_table(
                &rows,
                usize::try_from(*gap).unwrap_or(0),
                &right,
            )))
        }
        "parse_pem" => {
            let Some(Value::String(text)) = args.first() else {
                return Err(wrong());
            };
            Ok(result(parse_pem(text).map(|blocks| {
                list(blocks.into_iter().map(pem_value).collect())
            })))
        }
        "build_pem" => {
            let Some(Value::List(blocks)) = args.first() else {
                return Err(wrong());
            };
            Ok(string(build_pem(blocks)))
        }
        "parse_der" => {
            let Some(Value::Bytes(data)) = args.first() else {
                return Err(wrong());
            };
            Ok(result(crate::der::parse_der(data)))
        }
        "build_der" => {
            let Some(value) = args.first() else {
                return Err(wrong());
            };
            Ok(result(
                crate::der::build_der(value).map(|data| Value::Bytes(Arc::new(data))),
            ))
        }
        other => Err(format!("unknown function `encoding::{other}`")),
    }
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}

fn list(items: Vec<Value>) -> Value {
    Value::List(Arc::new(items))
}

fn result(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(value) => Value::Result {
            is_ok: true,
            val: Box::new(value),
        },
        Err(message) => crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID),
    }
}

/// The separator argument; the contract makes sure it is one character.
fn separator(arg: Option<&Value>) -> char {
    match arg {
        Some(Value::String(text)) => text.chars().next().unwrap_or(','),
        _ => ',',
    }
}

/// The rows of a CSV text. A field in `"` may hold the separator, line
/// breaks and `""` for a quote; a line ends with `\n` or `\r\n`; empty
/// lines are skipped. Every row has as many fields as the first.
fn parse_csv(text: &str, separator: char) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut chars = text.chars().peekable();
    let mut line = 1;
    while chars.peek().is_some() {
        let row_line = line;
        if matches!(chars.peek(), Some('\n' | '\r')) {
            if chars.next() == Some('\r') && chars.peek() == Some(&'\n') {
                chars.next();
            }
            line += 1;
            continue;
        }
        let mut row = Vec::new();
        loop {
            let mut field = String::new();
            if chars.peek() == Some(&'"') {
                chars.next();
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            field.push('"');
                        }
                        Some('"') => break,
                        Some(c) => {
                            if c == '\n' {
                                line += 1;
                            }
                            field.push(c);
                        }
                        None => {
                            return Err(format!(
                                "line {row_line}: a field opened with `\"` is never closed"
                            ));
                        }
                    }
                }
                match chars.peek() {
                    None | Some('\n' | '\r') => {}
                    Some(&c) if c == separator => {}
                    Some(&c) => {
                        return Err(format!(
                            "line {line}: {c:?} follows the closing `\"` of a field; a quote inside a quoted field is written `\"\"`"
                        ));
                    }
                }
            } else {
                while let Some(&c) = chars.peek() {
                    if c == separator || c == '\n' || c == '\r' {
                        break;
                    }
                    if c == '"' {
                        return Err(format!(
                            "line {line}: a `\"` inside a field that does not start with one; quote the field and write the quote as `\"\"`"
                        ));
                    }
                    field.push(c);
                    chars.next();
                }
            }
            row.push(field);
            match chars.next() {
                Some(c) if c == separator => continue,
                Some('\r') if chars.peek() == Some(&'\n') => {
                    chars.next();
                }
                _ => {}
            }
            line += 1;
            break;
        }
        if let Some(first) = rows.first()
            && first.len() != row.len()
        {
            return Err(format!(
                "line {row_line} has {} fields and the first row {}; every row has as many",
                row.len(),
                first.len()
            ));
        }
        rows.push(row);
    }
    Ok(rows)
}

fn build_csv(rows: &[Value], separator: char) -> String {
    let mut out = String::new();
    for row in rows {
        let Value::List(fields) = row else {
            continue;
        };
        let written: Vec<String> = fields
            .iter()
            .map(|field| match field {
                Value::String(text) => quoted_field(text, separator),
                _ => String::new(),
            })
            .collect();
        out.push_str(&written.join(&separator.to_string()));
        out.push('\n');
    }
    out
}

/// The rows in columns as wide as their widest cell, in characters.
fn build_table(rows: &[Vec<&str>], gap: usize, right: &[usize]) -> String {
    let mut widths: Vec<usize> = Vec::new();
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            let width = cell.chars().count();
            match widths.get_mut(column) {
                Some(widest) => *widest = (*widest).max(width),
                None => widths.push(width),
            }
        }
    }
    let mut out = String::new();
    for row in rows {
        let mut line = String::new();
        for (column, cell) in row.iter().enumerate() {
            if column > 0 {
                line.push_str(&" ".repeat(gap));
            }
            let fill = " ".repeat(widths[column] - cell.chars().count());
            if right.contains(&column) {
                line.push_str(&fill);
                line.push_str(cell);
            } else {
                line.push_str(cell);
                if column + 1 < row.len() {
                    line.push_str(&fill);
                }
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn quoted_field(text: &str, separator: char) -> String {
    let needs_quotes = text.contains(separator)
        || text.contains(['"', '\n', '\r'])
        || text.starts_with([' ', '\t']);
    if needs_quotes {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

struct PemBlock {
    label: String,
    headers: Vec<(String, String)>,
    data: Vec<u8>,
}

/// Every `-----BEGIN label-----` ... `-----END label-----` block of a text;
/// text around and between the blocks is skipped.
fn parse_pem(text: &str) -> Result<Vec<PemBlock>, String> {
    let mut blocks = Vec::new();
    let mut lines = text.lines().map(str::trim_end);
    while let Some(line) = lines.next() {
        let Some(label) = line
            .strip_prefix("-----BEGIN ")
            .and_then(|rest| rest.strip_suffix("-----"))
        else {
            continue;
        };
        let end = format!("-----END {label}-----");
        let mut headers = Vec::new();
        let mut body = String::new();
        let mut in_headers = true;
        let mut closed = false;
        for line in lines.by_ref() {
            if line == end {
                closed = true;
                break;
            }
            if in_headers {
                if let Some((key, value)) = line.split_once(':') {
                    headers.push((key.trim().to_string(), value.trim().to_string()));
                    continue;
                }
                in_headers = false;
                if line.is_empty() {
                    continue;
                }
            }
            body.push_str(line.trim());
        }
        if !closed {
            return Err(format!("the block `{label}` has no `{end}` line"));
        }
        let data = rsc_vm::decode_base64(&body)
            .ok_or_else(|| format!("the block `{label}` holds text that is not base64"))?;
        blocks.push(PemBlock {
            label: label.to_string(),
            headers,
            data,
        });
    }
    Ok(blocks)
}

fn pem_value(block: PemBlock) -> Value {
    let headers: MapEntries = block
        .headers
        .into_iter()
        .map(|(key, value)| (string(key), string(value)))
        .collect();
    Value::Struct(Arc::new(StructVal {
        name: "PemBlock".to_string(),
        fields: vec![
            ("label".to_string(), string(block.label)),
            ("headers".to_string(), Value::Map(Arc::new(headers))),
            ("data".to_string(), Value::Bytes(Arc::new(block.data))),
        ],
    }))
}

fn build_pem(blocks: &[Value]) -> String {
    let mut out = String::new();
    for block in blocks {
        let Value::Struct(block) = block else {
            continue;
        };
        let field = |name: &str| {
            block
                .fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value)
        };
        let label = match field("label") {
            Some(Value::String(label)) => label.as_str(),
            _ => "",
        };
        out.push_str(&format!("-----BEGIN {label}-----\n"));
        if let Some(Value::Map(headers)) = field("headers")
            && !headers.is_empty()
        {
            for (key, value) in headers.iter() {
                if let (Value::String(key), Value::String(value)) = (key, value) {
                    out.push_str(&format!("{key}: {value}\n"));
                }
            }
            out.push('\n');
        }
        if let Some(Value::Bytes(data)) = field("data") {
            let encoded = rsc_vm::encode_base64(data);
            for chunk in encoded.as_bytes().chunks(64) {
                out.push_str(&String::from_utf8_lossy(chunk));
                out.push('\n');
            }
        }
        out.push_str(&format!("-----END {label}-----\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_csv_fields_hold_separators_quotes_and_line_breaks() {
        let rows = parse_csv("a,\"b,\"\"c\"\"\nd\"\r\n\ne,f\n", ',').unwrap();

        assert_eq!(rows, vec![vec!["a", "b,\"c\"\nd"], vec!["e", "f"]]);
    }

    #[test]
    fn csv_row_with_another_number_of_fields_names_its_line() {
        let error = parse_csv("a,b\nc\n", ',').unwrap_err();

        assert!(error.starts_with("line 2 has 1 fields"), "{error}");
    }
}
