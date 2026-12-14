use std::collections::HashMap;
use std::sync::Mutex;

use rsc_leaf_sdk::serde_json::{Value, json};

static SEEN: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

fn slugify(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut last_dash = true;
    for ch in input.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// The slug of `title`, with `-2`, `-3`, ... from the second time on.
fn unique(title: &str) -> String {
    let slug = slugify(title);
    let mut seen = SEEN.lock().unwrap();
    let count = seen
        .get_or_insert_with(HashMap::new)
        .entry(slug.clone())
        .or_insert(0);
    *count += 1;
    if *count == 1 {
        slug
    } else {
        format!("{slug}-{count}")
    }
}

fn text(args: &[Value]) -> &str {
    args.first().and_then(|v| v.as_str()).unwrap_or("")
}

rsc_leaf_sdk::export_leaf! {
    functions: |name, args| match name {
        "slugify" => Ok(json!(slugify(text(args)))),
        other => Err(rsc_leaf_sdk::unknown_function(other)),
    },
    capabilities: |capability, method, args| match (capability, method) {
        ("Slug", "unique") => Ok(json!(unique(text(args)))),
        _ => Err(rsc_leaf_sdk::unknown_method(capability, method)),
    },
}
