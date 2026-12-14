//! The leaf of `bytes_leaf/` with the entry points that `export_leaf!`
//! produced before the wire format: interface 2, and `rsc_leaf_invoke` with
//! JSON, where `Bytes` are an array of numbers. It exports no
//! `rsc_leaf_wire`.

use rsc_leaf_sdk::serde_json::{Value, json};
use rsc_leaf_sdk::{LeafError, RscBuf};

fn bytes(args: &[Value]) -> Result<Vec<u8>, LeafError> {
    args.first()
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect()
        })
        .ok_or_else(|| LeafError::invalid("expected Bytes"))
}

fn int(value: Option<&Value>) -> i64 {
    value.and_then(Value::as_i64).unwrap_or(0)
}

fn functions(name: &str, args: &[Value]) -> Result<Value, LeafError> {
    match name {
        "reverse" => {
            let mut data = bytes(args)?;
            data.reverse();
            Ok(json!(data))
        }
        "digest" => {
            let data = bytes(args)?;
            Ok(json!({
                "size": data.len(),
                "first": data.first().map_or(-1, |&b| i64::from(b)),
                "last": data.last().map_or(-1, |&b| i64::from(b)),
            }))
        }
        "shape" => {
            let data = bytes(args)?;
            Ok(match data.first() {
                None => json!({ "type": "Empty" }),
                Some(&first) if data.iter().all(|&b| b == first) => {
                    json!({ "type": "Run", "byte": first, "times": data.len() })
                }
                Some(_) => json!({ "type": "Mixed", "value": [data.len()] }),
            })
        }
        "level" => Ok(json!(if int(args.first()) > 10 {
            "High"
        } else {
            "Low"
        })),
        "find" => match args.first().and_then(Value::as_str) {
            Some("one") => Ok(json!([1])),
            other => Err(LeafError::not_found(format!(
                "no entry `{}`",
                other.unwrap_or("")
            ))),
        },
        "describe" => {
            let shape = args.first().ok_or("no shape")?;
            Ok(json!(match shape.get("type").and_then(Value::as_str) {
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
            Ok(json!({
                "size": int(old.get("size")) + 1,
                "first": int(old.get("first")) + 1,
                "last": int(old.get("last")) + 1,
            }))
        }
        other => Err(rsc_leaf_sdk::unknown_function(other).into()),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rsc_leaf_interface() -> u32 {
    2
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[unsafe(no_mangle)]
pub extern "C" fn rsc_leaf_invoke(
    target_ptr: *const u8,
    target_len: usize,
    args_ptr: *const u8,
    args_len: usize,
) -> RscBuf {
    unsafe {
        rsc_leaf_sdk::dispatch_target(
            target_ptr,
            target_len,
            args_ptr,
            args_len,
            functions,
            rsc_leaf_sdk::__no_capabilities,
        )
    }
}

/// # Safety
/// `buf` must be one that `rsc_leaf_invoke` returned, freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsc_leaf_free(buf: RscBuf) {
    unsafe {
        rsc_leaf_sdk::free_rsc_buf(buf);
    }
}
