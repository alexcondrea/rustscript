//! The methods `std/text` gives a `String`. Positions, lengths and widths
//! count characters (Unicode scalar values), as `len` does.

use std::sync::Arc;

use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::{Value, quoted};

/// The `std/text` methods the VM provides; `len` belongs to the base.
const TEXT_METHODS: &[&str] = &[
    "capitalize",
    "chars",
    "code_points",
    "contains",
    "count",
    "ends_with",
    "equals_ignore_case",
    "index_of",
    "is_digit",
    "is_empty",
    "is_letter",
    "is_lower",
    "is_punctuation",
    "is_upper",
    "is_whitespace",
    "last_index_of",
    "lines",
    "pad_end",
    "pad_start",
    "quote",
    "repeat",
    "replace",
    "slice",
    "split",
    "split_once",
    "starts_with",
    "to_lower",
    "to_upper",
    "trim",
    "trim_end",
    "trim_prefix",
    "trim_start",
    "trim_suffix",
    "unquote",
    "words",
];

/// The most bytes `repeat` and the paddings build, so that a mistaken count
/// is an error instead of exhausting memory.
const MAX_BUILT_TEXT_BYTES: usize = 1 << 30;

pub(crate) fn is_text_method(method: &str) -> bool {
    TEXT_METHODS.contains(&method)
}

fn text(value: String) -> Value {
    Value::String(Arc::new(value))
}

fn texts<'a>(parts: impl Iterator<Item = &'a str>) -> Value {
    Value::List(Arc::new(parts.map(|part| text(part.to_string())).collect()))
}

fn str_arg<'a>(args: &'a [Value], index: usize, method: &str) -> Result<&'a str, String> {
    match args.get(index) {
        Some(Value::String(s)) => Ok(s.as_str()),
        _ => Err(format!("`{method}` expects a `String`")),
    }
}

fn int_arg(args: &[Value], index: usize, method: &str) -> Result<i64, String> {
    match args.get(index) {
        Some(Value::Int(n)) => Ok(*n),
        _ => Err(format!("`{method}` expects an `Int`")),
    }
}

/// A count or position that may be as large as an `Int`, as a `usize`.
fn count_arg(args: &[Value], index: usize, method: &str) -> Result<usize, String> {
    Ok(usize::try_from(int_arg(args, index, method)?).unwrap_or(usize::MAX))
}

/// The character position of a byte offset of `s`.
fn char_position(s: &str, byte: usize) -> Value {
    Value::Int(s[..byte].chars().count() as i64)
}

/// The byte offset of the character at `position`, or the end of `s`.
fn byte_offset(s: &str, position: usize) -> usize {
    s.char_indices()
        .nth(position)
        .map_or(s.len(), |(byte, _)| byte)
}

fn padding(s: &str, width: i64, fill: &str) -> Result<String, String> {
    let missing = usize::try_from(width)
        .unwrap_or(0)
        .saturating_sub(s.chars().count());
    if missing.saturating_mul(fill.len()) > MAX_BUILT_TEXT_BYTES {
        return Err(format!("a padded text of {width} characters is too long"));
    }
    Ok(fill.repeat(missing))
}

fn trimmed<'a>(s: &'a str, method: &str, chars: &str) -> &'a str {
    let listed = |c: char| chars.contains(c);
    match method {
        "trim_start" => s.trim_start_matches(listed),
        "trim_end" => s.trim_end_matches(listed),
        _ => s.trim_matches(listed),
    }
}

/// Whether a character is of the class a `std/text` `is_*` method asks
/// about, by its Unicode general category where Rust has no test of its own.
fn is_of_class(c: char, method: &str) -> bool {
    match method {
        "is_digit" => c.general_category() == GeneralCategory::DecimalNumber,
        "is_letter" => c.general_category_group() == GeneralCategoryGroup::Letter,
        "is_lower" => c.is_lowercase(),
        "is_punctuation" => c.general_category_group() == GeneralCategoryGroup::Punctuation,
        "is_upper" => c.is_uppercase(),
        _ => c.is_whitespace(),
    }
}

/// The text of a list of code points, `None` when one is not a Unicode
/// scalar value.
pub(crate) fn from_code_points(points: &[Value]) -> Option<String> {
    points
        .iter()
        .map(|point| match point {
            Value::Int(n) => u32::try_from(*n).ok().and_then(char::from_u32),
            _ => None,
        })
        .collect()
}

/// A base `to_base` and `Int.parse` know, from 2 to 36.
pub(crate) fn checked_base(base: i64, name: &str) -> Result<u32, String> {
    u32::try_from(base)
        .ok()
        .filter(|base| (2..=36).contains(base))
        .ok_or_else(|| format!("`{name}` needs a base from 2 to 36, found {base}"))
}

/// An optional `-` and the digits of the base, letters in either case.
pub(crate) fn parse_int(text: &str, base: u32) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(base)) {
        return None;
    }
    i64::from_str_radix(text, base).ok()
}

/// The digits of `n` in the base, letters in lower case, `-` in front of a
/// negative number.
pub(crate) fn int_to_base(n: i64, base: u32) -> String {
    let mut magnitude = n.unsigned_abs();
    let mut digits = Vec::new();
    loop {
        let digit = u32::try_from(magnitude % u64::from(base)).unwrap_or(0);
        digits.push(char::from_digit(digit, base).unwrap_or('0'));
        magnitude /= u64::from(base);
        if magnitude == 0 {
            break;
        }
    }
    if n < 0 {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

/// The text a string literal stands for, `None` when `literal` is not one:
/// quotes around it, the escapes of the language, and no `"` or `${` left
/// unescaped inside.
fn unquoted(literal: &str) -> Option<String> {
    let inner = literal.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => return None,
            '$' if chars.peek() == Some(&'{') => return None,
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '$' if chars.peek() == Some(&'{') => out.push('$'),
                'u' => {
                    if chars.next()? != '{' {
                        return None;
                    }
                    let mut hex = String::new();
                    loop {
                        match chars.next()? {
                            '}' => break,
                            digit if digit.is_ascii_hexdigit() && hex.len() < 6 => hex.push(digit),
                            _ => return None,
                        }
                    }
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            other => out.push(other),
        }
    }
    Some(out)
}

pub(crate) fn text_method(s: &str, method: &str, args: &[Value]) -> Result<Value, String> {
    Ok(match method {
        "capitalize" => {
            let mut chars = s.chars();
            text(match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            })
        }
        "chars" => Value::List(Arc::new(s.chars().map(|c| text(c.to_string())).collect())),
        "code_points" => Value::List(Arc::new(
            s.chars()
                .map(|c| Value::Int(i64::from(u32::from(c))))
                .collect(),
        )),
        "is_digit" | "is_letter" | "is_lower" | "is_punctuation" | "is_upper" | "is_whitespace" => {
            Value::Bool(!s.is_empty() && s.chars().all(|c| is_of_class(c, method)))
        }
        "contains" => Value::Bool(s.contains(str_arg(args, 0, method)?)),
        "count" => Value::Int(s.matches(str_arg(args, 0, method)?).count() as i64),
        "ends_with" => Value::Bool(s.ends_with(str_arg(args, 0, method)?)),
        "equals_ignore_case" => {
            let other = str_arg(args, 0, method)?;
            Value::Bool(
                s.chars()
                    .flat_map(char::to_lowercase)
                    .eq(other.chars().flat_map(char::to_lowercase)),
            )
        }
        "index_of" => Value::Option(
            s.find(str_arg(args, 0, method)?)
                .map(|byte| Box::new(char_position(s, byte))),
        ),
        "last_index_of" => Value::Option(
            s.rfind(str_arg(args, 0, method)?)
                .map(|byte| Box::new(char_position(s, byte))),
        ),
        "is_empty" => Value::Bool(s.is_empty()),
        "lines" => texts(s.lines()),
        "pad_start" | "pad_end" => {
            let fill = padding(s, int_arg(args, 0, method)?, str_arg(args, 1, method)?)?;
            text(if method == "pad_start" {
                format!("{fill}{s}")
            } else {
                format!("{s}{fill}")
            })
        }
        "repeat" => {
            let count = usize::try_from(int_arg(args, 0, method)?).unwrap_or(0);
            if count.saturating_mul(s.len()) > MAX_BUILT_TEXT_BYTES {
                return Err(format!(
                    "`repeat({count})` would build a text of more than {MAX_BUILT_TEXT_BYTES} bytes"
                ));
            }
            text(s.repeat(count))
        }
        "replace" => {
            let (from, to) = (str_arg(args, 0, method)?, str_arg(args, 1, method)?);
            text(s.replacen(from, to, count_arg(args, 2, method)?))
        }
        "slice" => {
            let from = byte_offset(s, count_arg(args, 0, method)?);
            let to = byte_offset(s, count_arg(args, 1, method)?).max(from);
            text(s[from..to].to_string())
        }
        "split" => texts(s.splitn(count_arg(args, 1, method)?, str_arg(args, 0, method)?)),
        "split_once" => Value::Option(s.split_once(str_arg(args, 0, method)?).map(
            |(before, after)| {
                Box::new(Value::Tuple(Arc::new(vec![
                    text(before.to_string()),
                    text(after.to_string()),
                ])))
            },
        )),
        "starts_with" => Value::Bool(s.starts_with(str_arg(args, 0, method)?)),
        "to_lower" => text(s.to_lowercase()),
        "to_upper" => text(s.to_uppercase()),
        "trim" | "trim_start" | "trim_end" => {
            text(trimmed(s, method, str_arg(args, 0, method)?).to_string())
        }
        "trim_prefix" => {
            let prefix = str_arg(args, 0, method)?;
            text(s.strip_prefix(prefix).unwrap_or(s).to_string())
        }
        "trim_suffix" => {
            let suffix = str_arg(args, 0, method)?;
            text(s.strip_suffix(suffix).unwrap_or(s).to_string())
        }
        "quote" => text(quoted(s)),
        "unquote" => Value::Option(unquoted(s).map(|value| Box::new(text(value)))),
        "words" => texts(s.split_whitespace()),
        _ => return Err(format!("unknown `String` method `{method}`")),
    })
}
