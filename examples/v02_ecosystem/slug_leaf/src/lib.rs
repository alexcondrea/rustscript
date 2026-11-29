rsc_leaf_sdk::export_leaf!(|method, args| {
    match method {
        "slugify" => {
            let input = args.first().and_then(|v| v.as_str()).unwrap_or("");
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
            Ok(rsc_leaf_sdk::serde_json::json!(slug))
        }
        other => Err(format!("unknown Slug method: {other}")),
    }
});
