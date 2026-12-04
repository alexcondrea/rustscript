use std::collections::HashMap;
use std::sync::Mutex;

use rsc_leaf_sdk::serde_json::{Value, json};

static STOCK: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);
static PRINTED: Mutex<i64> = Mutex::new(0);

fn text(args: &[Value]) -> String {
    args.first()
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// Every article starts with ten pieces.
fn take(sku: &str, count: i64) -> Result<i64, String> {
    let mut stock = STOCK.lock().unwrap();
    let left = stock
        .get_or_insert_with(HashMap::new)
        .entry(sku.to_string())
        .or_insert(10);
    if count > *left {
        return Err(format!("only {left} of `{sku}` left"));
    }
    *left -= count;
    Ok(*left)
}

rsc_leaf_sdk::export_leaf! {
    functions: |name, args| match name {
        "gross" => Ok(json!(args.first().and_then(|v| v.as_i64()).unwrap_or(0) * 119 / 100)),
        "labels::label" => Ok(json!({ "sku": text(args), "text": format!("[{}]", text(args)) })),
        other => Err(rsc_leaf_sdk::unknown_function(other)),
    },
    capabilities: |capability, method, args| match (capability, method) {
        ("Stock", "take") => {
            take(&text(args), args.get(1).and_then(|v| v.as_i64()).unwrap_or(0)).map(|left| json!(left))
        }
        ("Stock", "left") => take(&text(args), 0).map(|left| json!(left)),
        ("Printer", "print") => {
            let mut printed = PRINTED.lock().unwrap();
            *printed += 1;
            Ok(json!(*printed))
        }
        _ => Err(rsc_leaf_sdk::unknown_method(capability, method)),
    },
}
