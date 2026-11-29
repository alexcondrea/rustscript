//! SDK for wrapping Rust crates as dynamic RustScript Capability Leafs.
//!
//! External crates set `[lib] crate-type = ["cdylib"]`, depend on `rsc-leaf-sdk`,
//! and export their capability methods with [`export_leaf!`]:
//!
//! ```rust,ignore
//! rsc_leaf_sdk::export_leaf!(|method, args| {
//!     match method {
//!         "slugify" => {
//!             let input = args.first().and_then(|v| v.as_str()).unwrap_or("");
//!             Ok(rsc_leaf_sdk::serde_json::json!(input.to_lowercase()))
//!         }
//!         _ => Err(format!("unknown method: {method}")),
//!     }
//! });
//! ```

pub use serde;
pub use serde_json;

use std::mem::ManuallyDrop;

/// C ABI byte buffer returned across the dynamic Leaf plugin boundary.
///
/// The caller (`rsc-pkg`) reads `[ptr..ptr + len]` and immediately frees the
/// allocation via `rsc_leaf_free`.
#[repr(C)]
pub struct RscBuf {
    pub ptr: *mut u8,
    pub len: usize,
    pub cap: usize,
}

/// Encodes a capability invocation result (`Ok(val)` -> `{"ok": val}`,
/// `Err(msg)` -> `{"err": msg}`) into an owned [`RscBuf`].
pub fn into_rsc_buf(res: Result<serde_json::Value, String>) -> RscBuf {
    let envelope = match res {
        Ok(val) => serde_json::json!({ "ok": val }),
        Err(msg) => serde_json::json!({ "err": msg }),
    };
    let bytes = serde_json::to_vec(&envelope).unwrap_or_else(|e| {
        serde_json::to_vec(&serde_json::json!({ "err": format!("leaf serialization error: {e}") }))
            .unwrap_or_else(|_| b"{\"err\":\"leaf serialization error\"}".to_vec())
    });
    let mut buf = ManuallyDrop::new(bytes);
    RscBuf {
        ptr: buf.as_mut_ptr(),
        len: buf.len(),
        cap: buf.capacity(),
    }
}

/// Reclaims a [`RscBuf`] previously created by [`into_rsc_buf`].
///
/// # Safety
/// `buf` must have been returned by [`into_rsc_buf`] from the same allocator
/// and must not have been freed already.
pub unsafe fn free_rsc_buf(buf: RscBuf) {
    if !buf.ptr.is_null() && buf.cap > 0 {
        unsafe {
            drop(Vec::from_raw_parts(buf.ptr, buf.len, buf.cap));
        }
    }
}

/// Low-level invocation helper used by [`export_leaf!`].
///
/// # Safety
/// `method_ptr` (if `method_len > 0`) and `args_ptr` (if `args_len > 0`) must
/// point to valid UTF-8 byte slices for the duration of the call.
pub unsafe fn dispatch_raw_invocation<F>(
    method_ptr: *const u8,
    method_len: usize,
    args_ptr: *const u8,
    args_len: usize,
    handler: F,
) -> RscBuf
where
    F: FnOnce(&str, &[serde_json::Value]) -> Result<serde_json::Value, String>,
{
    let method_bytes = if method_len == 0 {
        &[][..]
    } else if method_ptr.is_null() {
        return into_rsc_buf(Err("null method pointer".to_string()));
    } else {
        unsafe { std::slice::from_raw_parts(method_ptr, method_len) }
    };

    let Ok(method) = std::str::from_utf8(method_bytes) else {
        return into_rsc_buf(Err("method name is not valid UTF-8".to_string()));
    };

    let args: Vec<serde_json::Value> = if args_len == 0 {
        Vec::new()
    } else if args_ptr.is_null() {
        return into_rsc_buf(Err("null args pointer".to_string()));
    } else {
        let args_bytes = unsafe { std::slice::from_raw_parts(args_ptr, args_len) };
        match serde_json::from_slice(args_bytes) {
            Ok(parsed) => parsed,
            Err(e) => {
                return into_rsc_buf(Err(format!("invalid JSON argument array: {e}")));
            }
        }
    };

    let result = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        handler(method, &args)
    })) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(|s| s.as_str()))
                .unwrap_or("unknown panic");
            Err(format!("leaf panicked in `{method}`: {msg}"))
        }
    };

    into_rsc_buf(result)
}

#[doc(hidden)]
pub fn __coerce_handler<F>(handler: F) -> F
where
    F: FnOnce(&str, &[serde_json::Value]) -> Result<serde_json::Value, String>,
{
    handler
}

/// Exports the C ABI entrypoints (`rsc_leaf_invoke` and `rsc_leaf_free`) for a
/// dynamic RustScript Capability Leaf (`cdylib`).
#[macro_export]
macro_rules! export_leaf {
    ($handler:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_invoke(
            method_ptr: *const u8,
            method_len: usize,
            args_ptr: *const u8,
            args_len: usize,
        ) -> $crate::RscBuf {
            let handler = $crate::__coerce_handler($handler);
            unsafe {
                $crate::dispatch_raw_invocation(
                    method_ptr,
                    method_len,
                    args_ptr,
                    args_len,
                    handler,
                )
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn rsc_leaf_free(buf: $crate::RscBuf) {
            unsafe {
                $crate::free_rsc_buf(buf);
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    export_leaf!(|method, args| {
        match method {
            "echo" => Ok(args.first().cloned().unwrap_or(serde_json::Value::Null)),
            "fail" => Err("boom".to_string()),
            other => Err(format!("unknown method: {other}")),
        }
    });

    #[test]
    fn roundtrips_ok_and_err_across_c_abi() {
        let method = b"echo";
        let args = br#"["hello"]"#;
        let buf = rsc_leaf_invoke(method.as_ptr(), method.len(), args.as_ptr(), args.len());
        let json: serde_json::Value = unsafe {
            let slice = std::slice::from_raw_parts(buf.ptr, buf.len);
            let parsed = serde_json::from_slice(slice).unwrap();
            rsc_leaf_free(buf);
            parsed
        };
        assert_eq!(json, serde_json::json!({ "ok": "hello" }));

        let fail_method = b"fail";
        let buf = rsc_leaf_invoke(
            fail_method.as_ptr(),
            fail_method.len(),
            b"[]".as_ptr(),
            2,
        );
        let json: serde_json::Value = unsafe {
            let slice = std::slice::from_raw_parts(buf.ptr, buf.len);
            let parsed = serde_json::from_slice(slice).unwrap();
            rsc_leaf_free(buf);
            parsed
        };
        assert_eq!(json, serde_json::json!({ "err": "boom" }));
    }
}
