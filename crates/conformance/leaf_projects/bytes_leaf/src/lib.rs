//! The functions of `contract.rsx` over `LeafValue`: `Bytes` arrive and
//! leave as raw bytes through the wire format.

use std::borrow::Cow;

use rsc_leaf_sdk::{LeafError, LeafValue};

fn bytes(args: &[LeafValue]) -> Result<Cow<'_, [u8]>, LeafError> {
    args.first()
        .and_then(LeafValue::as_bytes)
        .ok_or_else(|| LeafError::invalid("expected Bytes"))
}

fn int(value: Option<&LeafValue>) -> i64 {
    value.and_then(LeafValue::as_i64).unwrap_or(0)
}

fn digest(size: i64, first: i64, last: i64) -> LeafValue {
    LeafValue::object([
        ("size", LeafValue::Int(size)),
        ("first", LeafValue::Int(first)),
        ("last", LeafValue::Int(last)),
    ])
}

rsc_leaf_sdk::export_leaf! {
    value_functions: |name, args| match name {
        "reverse" => {
            let mut data = bytes(args)?.into_owned();
            data.reverse();
            Ok(LeafValue::Bytes(data))
        }
        "digest" => {
            let data = bytes(args)?;
            Ok(digest(
                data.len() as i64,
                data.first().map_or(-1, |&b| i64::from(b)),
                data.last().map_or(-1, |&b| i64::from(b)),
            ))
        }
        "shape" => {
            let data = bytes(args)?;
            Ok(match data.first() {
                None => LeafValue::object([("type", LeafValue::from("Empty"))]),
                Some(&first) if data.iter().all(|&b| b == first) => LeafValue::object([
                    ("type", LeafValue::from("Run")),
                    ("byte", LeafValue::Int(i64::from(first))),
                    ("times", LeafValue::Int(data.len() as i64)),
                ]),
                Some(_) => LeafValue::object([
                    ("type", LeafValue::from("Mixed")),
                    ("value", LeafValue::List(vec![LeafValue::Int(data.len() as i64)])),
                ]),
            })
        }
        "level" => Ok(LeafValue::from(if int(args.first()) > 10 { "High" } else { "Low" })),
        "find" => match args.first().and_then(LeafValue::as_str) {
            Some("one") => Ok(LeafValue::Bytes(vec![1])),
            other => Err(LeafError::not_found(format!("no entry `{}`", other.unwrap_or("")))),
        },
        "describe" => {
            let shape = args.first().ok_or("no shape")?;
            Ok(LeafValue::from(match shape.get("type").and_then(LeafValue::as_str) {
                Some("Run") => format!(
                    "{} times {}",
                    int(shape.get("times")),
                    int(shape.get("byte"))
                ),
                Some(other) => other.to_string(),
                None => "?".to_string(),
            }))
        }
        "grow" => {
            let old = args.first().ok_or("no digest")?;
            Ok(digest(
                int(old.get("size")) + 1,
                int(old.get("first")) + 1,
                int(old.get("last")) + 1,
            ))
        }
        other => Err(rsc_leaf_sdk::unknown_function(other).into()),
    },
}
