//! A leaf library of interface 1: the entry points that `export_leaf!`
//! produced before a library said which interface it speaks. It has no
//! `rsc_leaf_interface`, and `rsc_leaf_invoke` is called with the bare name
//! of a method of its one capability.

use rsc_leaf_sdk::RscBuf;
use rsc_leaf_sdk::serde_json::{Value, json};

fn handle(method: &str, args: &[Value]) -> Result<Value, String> {
    match method {
        "reverse" => {
            let text = args.first().and_then(|v| v.as_str()).unwrap_or("");
            Ok(json!(text.chars().rev().collect::<String>()))
        }
        other => Err(format!("unknown Legacy method: {other}")),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rsc_leaf_invoke(
    method_ptr: *const u8,
    method_len: usize,
    args_ptr: *const u8,
    args_len: usize,
) -> RscBuf {
    unsafe {
        rsc_leaf_sdk::dispatch_raw_invocation(method_ptr, method_len, args_ptr, args_len, handle)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsc_leaf_free(buf: RscBuf) {
    unsafe {
        rsc_leaf_sdk::free_rsc_buf(buf);
    }
}
