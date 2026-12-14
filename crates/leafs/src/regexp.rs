//! `std/regex`: regular expressions without back references, matched in
//! time linear in the text. The classes `\w`, `\d`, `\s`, the boundary `\b`
//! and case-insensitive matching are ASCII only, and `\p{...}` is not a
//! pattern, which keeps the engine small. A `Regex` value holds its pattern;
//! the compiled form is kept in a bounded cache by pattern text.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use rsc_vm::{
    CapabilityCallCtx, ERROR_KIND_INVALID, HostCapabilityHandler, MapEntries, StructVal, Value,
};

use crate::{make_ok_result, std_error_result_of_kind};

/// How many compiled patterns the cache keeps before it starts over, so a
/// server that parses patterns from its requests does not grow without end.
const CACHE_LIMIT: usize = 256;

pub fn make_regex_handler() -> HostCapabilityHandler {
    Arc::new(handle_regex)
}

fn handle_regex(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`regex::{}` expects a `String`", ctx.method)),
    };
    let limit = |at: usize| match args.get(at) {
        Some(Value::Int(limit)) => usize::try_from(*limit).unwrap_or(0),
        _ => usize::MAX,
    };
    match ctx.method {
        "parse" => {
            let pattern = text(0)?;
            Ok(match compiled(pattern) {
                Ok(_) => make_ok_result(regex_value(pattern)),
                Err(message) => std_error_result_of_kind(message, ERROR_KIND_INVALID),
            })
        }
        "escape" => Ok(string(regex_lite::escape(text(0)?))),
        "is_match" => Ok(Value::Bool(regex_arg(args)?.is_match(text(1)?))),
        "find" => {
            let regex = regex_arg(args)?;
            let haystack = text(1)?;
            Ok(Value::Option(regex.captures(haystack).map(|captures| {
                Box::new(match_value(&regex, haystack, &captures, &mut (0, 0)))
            })))
        }
        "find_all" => {
            let regex = regex_arg(args)?;
            let haystack = text(1)?;
            let mut cursor = (0, 0);
            let matches = regex
                .captures_iter(haystack)
                .take(limit(2))
                .map(|captures| match_value(&regex, haystack, &captures, &mut cursor))
                .collect();
            Ok(Value::List(Arc::new(matches)))
        }
        "replace" => {
            let regex = regex_arg(args)?;
            let haystack = text(1)?;
            let with = text(2)?;
            let replaced = match limit(3) {
                0 => haystack.to_string(),
                limit => regex.replacen(haystack, limit, with).into_owned(),
            };
            Ok(string(replaced))
        }
        "split" => {
            let regex = regex_arg(args)?;
            let pieces = regex
                .splitn(text(1)?, limit(2).max(1))
                .map(|piece| string(piece.to_string()))
                .collect();
            Ok(Value::List(Arc::new(pieces)))
        }
        other => Err(format!("unknown function `regex::{other}`")),
    }
}

/// The compiled form of `pattern`, or what is wrong with it.
fn compiled(pattern: &str) -> Result<Arc<regex_lite::Regex>, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<regex_lite::Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(found) = cache
        .lock()
        .ok()
        .and_then(|cache| cache.get(pattern).cloned())
    {
        return Ok(found);
    }
    let regex =
        Arc::new(regex_lite::Regex::new(pattern).map_err(|error| syntax_error(pattern, &error))?);
    if let Ok(mut cache) = cache.lock() {
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(pattern.to_string(), regex.clone());
    }
    Ok(regex)
}

/// What is wrong with `pattern`, or `None` for a regular expression.
pub(crate) fn pattern_error(pattern: &str) -> Option<String> {
    compiled(pattern).err()
}

/// The error of a pattern that does not compile, in one line.
fn syntax_error(pattern: &str, error: &regex_lite::Error) -> String {
    format!("pattern `{pattern}` is not a regular expression: {error}")
}

/// The compiled pattern of the `Regex` that is the first argument.
fn regex_arg(args: &[Value]) -> Result<Arc<regex_lite::Regex>, String> {
    let pattern = match args.first() {
        Some(Value::Struct(value)) => value
            .fields
            .iter()
            .find(|(name, _)| name == "pattern")
            .and_then(|(_, pattern)| match pattern {
                Value::String(pattern) => Some(pattern.clone()),
                _ => None,
            }),
        _ => None,
    };
    let Some(pattern) = pattern else {
        return Err("`regex::` functions expect a `Regex`".into());
    };
    compiled(&pattern).map_err(|message| format!("{message}; make a `Regex` with `regex::parse`"))
}

fn regex_value(pattern: &str) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Regex".to_string(),
        fields: vec![("pattern".to_string(), string(pattern.to_string()))],
    }))
}

/// A `Match` with its positions in characters. `cursor` is a byte offset
/// at or before the match with its position in characters, moved to the
/// start of the match, so the matches of one text are counted once.
fn match_value(
    regex: &regex_lite::Regex,
    haystack: &str,
    captures: &regex_lite::Captures<'_>,
    cursor: &mut (usize, usize),
) -> Value {
    let whole = captures.get(0).expect("group 0 is the whole match");
    let base_char = cursor.1 + haystack[cursor.0..whole.start()].chars().count();
    *cursor = (whole.start(), base_char);
    let char_at = |byte: usize| {
        if byte >= whole.start() {
            base_char + haystack[whole.start()..byte].chars().count()
        } else {
            haystack[..byte].chars().count()
        }
    };
    let group = |found: regex_lite::Match<'_>| {
        let start = char_at(found.start());
        let end = start + found.as_str().chars().count();
        Value::Struct(Arc::new(StructVal {
            name: "Group".to_string(),
            fields: vec![
                ("text".to_string(), string(found.as_str().to_string())),
                ("start".to_string(), int(start)),
                ("end".to_string(), int(end)),
            ],
        }))
    };
    let groups: MapEntries = (1..captures.len())
        .filter_map(|index| captures.get(index).map(|found| (int(index), group(found))))
        .collect();
    let named: MapEntries = regex
        .capture_names()
        .flatten()
        .filter_map(|name| {
            captures
                .name(name)
                .map(|found| (string(name.to_string()), group(found)))
        })
        .collect();
    let start = base_char;
    let end = start + whole.as_str().chars().count();
    Value::Struct(Arc::new(StructVal {
        name: "Match".to_string(),
        fields: vec![
            ("text".to_string(), string(whole.as_str().to_string())),
            ("start".to_string(), int(start)),
            ("end".to_string(), int(end)),
            ("groups".to_string(), Value::Map(Arc::new(groups))),
            ("named".to_string(), Value::Map(Arc::new(named))),
        ],
    }))
}

fn int(value: usize) -> Value {
    Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_error_says_what_is_wrong() {
        assert_eq!(
            pattern_error("ab(c").as_deref(),
            Some(
                "pattern `ab(c` is not a regular expression: found open group without closing ')'"
            )
        );
    }
}
