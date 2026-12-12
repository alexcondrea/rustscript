use rsc_leaf_sdk::LeafError;
use rsc_leaf_sdk::serde_json::{Value, json};

fn text(args: &[Value]) -> &str {
    args.first().and_then(|v| v.as_str()).unwrap_or("")
}

fn word(text: &str) -> Value {
    json!({ "text": text, "length": text.chars().count() })
}

rsc_leaf_sdk::export_leaf! {
    functions: |name, args| match name {
        "shout" => Ok(json!(text(args).to_uppercase())),
        "stats" => Ok(json!({
            "words": text(args).split_whitespace().count(),
            "letters": text(args).chars().filter(|c| c.is_alphabetic()).count(),
        })),
        "number" => text(args)
            .trim()
            .parse::<i64>()
            .map(|n| json!(n))
            .map_err(|_| format!("`{}` is not a number", text(args)).into()),
        "repeat" => {
            let times = args.get(1).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            Ok(json!(text(args).repeat(times)))
        }
        "broken" => Err(format!("cannot handle `{}`", text(args)).into()),
        "lookup" => match text(args) {
            "one" => Ok(json!(1)),
            other => Err(LeafError::not_found(format!("no entry `{other}`"))),
        },
        "words::split" => Ok(Value::Array(
            text(args).split_whitespace().map(word).collect(),
        )),
        "words::longest" => {
            let words = args.first().and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let longest = words
                .into_iter()
                .max_by_key(|w| w.get("length").and_then(|n| n.as_u64()).unwrap_or(0));
            Ok(longest.unwrap_or(Value::Null))
        }
        other => Err(rsc_leaf_sdk::unknown_function(other).into()),
    },
}
