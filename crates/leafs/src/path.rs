//! `std/path`: paths with `/` between their parts, taken apart, cleaned,
//! joined and matched as text, without looking at the disk.

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, ERROR_KIND_INVALID, HostCapabilityHandler, Value};

use crate::{make_ok_result, std_error_result_of_kind};

pub fn make_path_handler() -> HostCapabilityHandler {
    Arc::new(handle_path)
}

fn handle_path(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`path::{}` expects a `String`", ctx.method)),
    };
    match ctx.method {
        "join" => {
            let Some(Value::List(parts)) = args.first() else {
                return Err("`path::join` expects `List<String>`".into());
            };
            let mut texts = Vec::with_capacity(parts.len());
            for part in parts.iter() {
                let Value::String(part) = part else {
                    return Err("`path::join` expects `List<String>`".into());
                };
                texts.push(part.as_str());
            }
            Ok(string(join(&texts)))
        }
        "clean" => Ok(string(clean(text(0)?))),
        "dir" => Ok(string(dir(text(0)?))),
        "base" => Ok(string(base(text(0)?))),
        "ext" => Ok(string(ext(text(0)?).to_string())),
        "is_abs" => Ok(Value::Bool(text(0)?.starts_with('/'))),
        "relative" => Ok(match relative(text(0)?, text(1)?) {
            Ok(path) => make_ok_result(string(path)),
            Err(message) => std_error_result_of_kind(message, ERROR_KIND_INVALID),
        }),
        "matches" => matches(text(0)?, text(1)?).map(Value::Bool),
        other => Err(format!("unknown function `path::{other}`")),
    }
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}

pub(crate) fn join(parts: &[&str]) -> String {
    let joined = parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("/");
    if joined.is_empty() {
        String::new()
    } else {
        clean(&joined)
    }
}

pub(crate) fn clean(path: &str) -> String {
    if path.is_empty() {
        return ".".into();
    }
    let rooted = path.starts_with('/');
    let mut kept: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => match kept.last() {
                Some(&last) if last != ".." => {
                    kept.pop();
                }
                _ if rooted => {}
                _ => kept.push(".."),
            },
            _ => kept.push(part),
        }
    }
    let body = kept.join("/");
    match (rooted, body.is_empty()) {
        (true, _) => format!("/{body}"),
        (false, true) => ".".into(),
        (false, false) => body,
    }
}

fn dir(path: &str) -> String {
    match path.rfind('/') {
        Some(at) => clean(&path[..=at]),
        None => ".".into(),
    }
}

fn base(path: &str) -> String {
    if path.is_empty() {
        return ".".into();
    }
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".into();
    }
    match trimmed.rfind('/') {
        Some(at) => trimmed[at + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

fn ext(path: &str) -> &str {
    for (at, c) in path.char_indices().rev() {
        match c {
            '/' => return "",
            '.' => return &path[at..],
            _ => {}
        }
    }
    ""
}

fn relative(base: &str, target: &str) -> Result<String, String> {
    let (base_clean, target_clean) = (clean(base), clean(target));
    if base_clean.starts_with('/') != target_clean.starts_with('/') {
        return Err(format!(
            "`{target}` cannot be made relative to `{base}`: one is absolute and the other is not"
        ));
    }
    let parts = |path: &str| -> Vec<String> {
        path.split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .map(str::to_string)
            .collect()
    };
    let (from, to) = (parts(&base_clean), parts(&target_clean));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    if from[shared..].iter().any(|part| part == "..") {
        return Err(format!(
            "`{target}` cannot be made relative to `{base}`: `{base}` climbs out with `..` further than `{target}`"
        ));
    }
    let mut steps: Vec<&str> = vec![".."; from.len() - shared];
    steps.extend(to[shared..].iter().map(String::as_str));
    Ok(if steps.is_empty() {
        ".".into()
    } else {
        steps.join("/")
    })
}

fn matches(pattern: &str, path: &str) -> Result<bool, String> {
    let pattern: Vec<char> = pattern.chars().collect();
    let path: Vec<char> = path.chars().collect();
    match_from(&pattern, &path).map_err(|()| {
        format!(
            "the pattern `{}` has a `[` without its `]`",
            pattern.iter().collect::<String>()
        )
    })
}

/// Whether `path` matches `pattern` from their starts. A `*` tries every
/// run of characters other than `/`, shortest first.
fn match_from(pattern: &[char], path: &[char]) -> Result<bool, ()> {
    let Some((&first, rest)) = pattern.split_first() else {
        return Ok(path.is_empty());
    };
    match first {
        '*' => {
            for taken in 0..=path.len() {
                if match_from(rest, &path[taken..])? {
                    return Ok(true);
                }
                if path.get(taken) == Some(&'/') {
                    break;
                }
            }
            Ok(false)
        }
        '?' => match path.split_first() {
            Some((&c, path_rest)) if c != '/' => match_from(rest, path_rest),
            _ => Ok(false),
        },
        '[' => {
            let (in_set, after) = class(rest, path.first().copied())?;
            match path.split_first() {
                Some((&c, path_rest)) if c != '/' && in_set => match_from(after, path_rest),
                _ => Ok(false),
            }
        }
        '\\' => match (rest.split_first(), path.split_first()) {
            (Some((&literal, pattern_rest)), Some((&c, path_rest))) if literal == c => {
                match_from(pattern_rest, path_rest)
            }
            _ => Ok(false),
        },
        literal => match path.split_first() {
            Some((&c, path_rest)) if c == literal => match_from(rest, path_rest),
            _ => Ok(false),
        },
    }
}

/// Whether `c` is in the class that `pattern` starts (after its `[`), and
/// the pattern after the class's `]`.
fn class(pattern: &[char], c: Option<char>) -> Result<(bool, &[char]), ()> {
    let (negated, mut at) = match pattern.first() {
        Some('^') => (true, 1),
        _ => (false, 0),
    };
    let mut found = false;
    let mut first = true;
    loop {
        let Some(&low) = pattern.get(at) else {
            return Err(());
        };
        if low == ']' && !first {
            return Ok((c.is_some() && found != negated, &pattern[at + 1..]));
        }
        first = false;
        let (low, next) = if low == '\\' {
            (*pattern.get(at + 1).ok_or(())?, at + 2)
        } else {
            (low, at + 1)
        };
        let (high, next) = match (pattern.get(next), pattern.get(next + 1)) {
            (Some('-'), Some(&high)) if high != ']' => (high, next + 2),
            _ => (low, next),
        };
        if c.is_some_and(|c| low <= c && c <= high) {
            found = true;
        }
        at = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_follows_the_rules_of_a_lexical_path() {
        let cases = [
            ("", "."),
            ("a//b/./c/..", "a/b"),
            ("/../a", "/a"),
            ("../../a/..", "../.."),
            ("a/b/", "a/b"),
            ("/", "/"),
        ];
        for (path, cleaned) in cases {
            assert_eq!(clean(path), cleaned, "{path}");
        }
    }

    #[test]
    fn relative_climbs_up_and_down() {
        assert_eq!(relative("/a/b/c", "/a/d").unwrap(), "../../d");
        assert_eq!(relative("a", "a").unwrap(), ".");
        assert!(relative("..", "a").is_err());
    }

    #[test]
    fn matches_stops_a_star_at_a_slash() {
        assert_eq!(matches("*.rsx", "a.rsx"), Ok(true));
        assert_eq!(matches("*.rsx", "src/a.rsx"), Ok(false));
        assert_eq!(matches("src/[a-c]?.rsx", "src/b1.rsx"), Ok(true));
        assert_eq!(matches("[^a]", "a"), Ok(false));
        assert_eq!(matches(r"\*", "*"), Ok(true));
        assert!(matches("[a", "a").is_err());
    }
}
