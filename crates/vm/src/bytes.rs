//! The methods of `Bytes` that find, compare and cut bytes, the byte forms
//! of the `std/text` methods. Every position counts bytes.

use std::sync::Arc;

use crate::Value;

/// The methods this module answers, sorted by name.
pub(crate) const METHODS: &[&str] = &[
    "contains",
    "ends_with",
    "index_of",
    "last_index_of",
    "slice",
    "split",
    "starts_with",
];

pub(crate) fn method(data: &[u8], method: &str, args: &[Value]) -> Result<Value, String> {
    Ok(match method {
        "contains" => Value::Bool(find(data, part(args, method)?).is_some()),
        "ends_with" => Value::Bool(data.ends_with(part(args, method)?)),
        "starts_with" => Value::Bool(data.starts_with(part(args, method)?)),
        "index_of" => position(find(data, part(args, method)?)),
        "last_index_of" => position(rfind(data, part(args, method)?)),
        "slice" => {
            let start = position_arg(args, 0)?.unwrap_or(0);
            let end = position_arg(args, 1)?.unwrap_or(usize::MAX);
            if end < start {
                return Err(format!(
                    "the end of a slice comes at or after its start, found `slice({start}, {end})`"
                ));
            }
            let from = start.min(data.len());
            let to = end.min(data.len());
            bytes(data[from..to].to_vec())
        }
        "split" => {
            let sep = part(args, method)?;
            if sep.is_empty() {
                return Err(
                    "`split` needs a separator of one or more bytes; one byte is `data.slice(i, i + 1)`"
                        .into(),
                );
            }
            let mut pieces = Vec::new();
            let mut rest = data;
            while let Some(at) = find(rest, sep) {
                pieces.push(bytes(rest[..at].to_vec()));
                rest = &rest[at + sep.len()..];
            }
            pieces.push(bytes(rest.to_vec()));
            Value::List(Arc::new(pieces))
        }
        other => return Err(format!("`Bytes` has no method `{other}`")),
    })
}

fn bytes(data: Vec<u8>) -> Value {
    Value::Bytes(Arc::new(data))
}

fn position(at: Option<usize>) -> Value {
    Value::Option(at.map(|at| Box::new(Value::Int(at as i64))))
}

fn part<'a>(args: &'a [Value], method: &str) -> Result<&'a [u8], String> {
    match args.first() {
        Some(Value::Bytes(part)) => Ok(part.as_slice()),
        _ => Err(format!("`{method}` expects `Bytes`")),
    }
}

/// The position at `index` of the arguments, `None` when it is left out.
fn position_arg(args: &[Value], index: usize) -> Result<Option<usize>, String> {
    match args.get(index) {
        None => Ok(None),
        Some(Value::Int(n)) if *n < 0 => Err(format!(
            "positions count bytes from 0, found `{n}` in `slice`"
        )),
        Some(Value::Int(n)) => Ok(Some(usize::try_from(*n).unwrap_or(usize::MAX))),
        Some(_) => Err("`slice` expects `Int` positions".into()),
    }
}

pub(crate) fn find(data: &[u8], part: &[u8]) -> Option<usize> {
    if part.is_empty() {
        return Some(0);
    }
    data.windows(part.len()).position(|window| window == part)
}

fn rfind(data: &[u8], part: &[u8]) -> Option<usize> {
    if part.is_empty() {
        return Some(data.len());
    }
    data.windows(part.len()).rposition(|window| window == part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(text: &str) -> Value {
        bytes(text.as_bytes().to_vec())
    }

    fn texts(value: Value) -> Vec<String> {
        let Value::List(items) = value else {
            panic!("a list");
        };
        items
            .iter()
            .map(|item| match item {
                Value::Bytes(data) => String::from_utf8_lossy(data).into_owned(),
                _ => panic!("bytes"),
            })
            .collect()
    }

    #[test]
    fn split_keeps_empty_pieces_at_both_ends() {
        assert_eq!(
            texts(method(b",a,,b,", "split", &[data(",")]).unwrap()),
            ["", "a", "", "b", ""]
        );
    }

    #[test]
    fn last_index_of_an_empty_part_is_the_length() {
        assert_eq!(
            method(b"abc", "last_index_of", &[data("")]).unwrap(),
            Value::Option(Some(Box::new(Value::Int(3))))
        );
    }

    #[test]
    fn slice_with_a_negative_start_is_an_error() {
        assert!(method(b"abc", "slice", &[Value::Int(-1)]).is_err());
    }
}
