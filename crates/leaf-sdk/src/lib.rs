//! SDK for wrapping Rust crates as native RustScript leafs.
//!
//! A leaf is a package whose code is a Rust library. Its contract
//! (`contract.rsx`) declares what the library offers: plain functions, which
//! are pure, and capabilities, whose methods may have an effect. The crate
//! sets `[lib] crate-type = ["cdylib"]`, depends on `rsc-leaf-sdk`, and
//! exports both with [`export_leaf!`]:
//!
//! ```rust,ignore
//! rsc_leaf_sdk::export_leaf! {
//!     // `pub fn slugify(title: String) -> String` in `contract.rsx`, and
//!     // `pub fn escape(text: String) -> String` in `contract/query.rsx`.
//!     functions: |name, args| match name {
//!         "slugify" => Ok(rsc_leaf_sdk::serde_json::json!(slug(args))),
//!         "query::escape" => Ok(rsc_leaf_sdk::serde_json::json!(escape(args))),
//!         other => Err(rsc_leaf_sdk::unknown_function(other)),
//!     },
//!     // `pub capability Slug { fn unique(title: String) -> String }`.
//!     capabilities: |capability, method, args| match (capability, method) {
//!         ("Slug", "unique") => Ok(rsc_leaf_sdk::serde_json::json!(unique(args))),
//!         _ => Err(rsc_leaf_sdk::unknown_method(capability, method)),
//!     },
//! }
//! ```
//!
//! Either part may be left out. A leaf with one capability and no plain
//! functions can pass the method handler alone, as leafs written for
//! interface 1 do:
//!
//! ```rust,ignore
//! rsc_leaf_sdk::export_leaf!(|method, args| {
//!     match method {
//!         "unique" => Ok(rsc_leaf_sdk::serde_json::json!(unique(args))),
//!         _ => Err(format!("unknown method: {method}")),
//!     }
//! });
//! ```
//!
//! A handler's error is a `String`, which `rsc` turns into an `Error` of kind
//! `Internal`, or a [`LeafError`] that names the kind (`.into()` turns a
//! `String` into one of kind `Internal`). A handler that never fails names its
//! error type: `Ok::<_, String>(...)`.
//!
//! ```rust,ignore
//! ("Users", "find") => match find(args) {
//!     Some(user) => Ok(rsc_leaf_sdk::serde_json::json!(user)),
//!     None => Err(rsc_leaf_sdk::LeafError::not_found("no such user")),
//! },
//! ```

pub use serde;
pub use serde_json;

use std::mem::ManuallyDrop;

/// The interface between `rsc` and a leaf library that this SDK speaks. A
/// library exports it as `rsc_leaf_interface`; one without that symbol
/// speaks interface 1.
///
/// - 1: `rsc_leaf_invoke` is called with the name of a method of the one
///   capability of the leaf.
/// - 2: it is called with a target: `Capability.method` for a method of a
///   capability, and `name` or `module::name` for a plain function of the
///   root contract or of the contract of a module.
pub const LEAF_INTERFACE: u32 = 2;

/// What `rsc` calls in a leaf library of interface 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// A plain function: `slugify`, or `query::escape` for one of the
    /// module `query`.
    Function(&'a str),
    /// A method of a capability.
    Method {
        capability: &'a str,
        method: &'a str,
    },
}

/// Reads the target that `rsc` passes to `rsc_leaf_invoke`: a capability
/// method is written with a dot, a plain function without one.
pub fn parse_target(target: &str) -> Target<'_> {
    match target.split_once('.') {
        Some((capability, method)) => Target::Method { capability, method },
        None => Target::Function(target),
    }
}

/// The error of a function handler for a name the leaf does not have.
pub fn unknown_function(name: &str) -> String {
    format!("the leaf library has no function `{name}`")
}

/// The error of a capability handler for a method the leaf does not have.
pub fn unknown_method(capability: &str, method: &str) -> String {
    format!("the leaf library has no method `{capability}.{method}`")
}

/// The `ErrorKind` of the `Error` a leaf returns, as RustScript has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Bad input from the caller's data.
    Invalid,
    /// What the call asks for does not exist.
    NotFound,
    /// The call clashes with the state it would change.
    Conflict,
    /// Anything else.
    Internal,
}

impl ErrorKind {
    /// The name of the variant in RustScript.
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::Invalid => "Invalid",
            ErrorKind::NotFound => "NotFound",
            ErrorKind::Conflict => "Conflict",
            ErrorKind::Internal => "Internal",
        }
    }
}

/// An error of a handler with its kind. A `String` error is one of kind
/// `Internal`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafError {
    pub message: String,
    pub kind: ErrorKind,
}

impl LeafError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind,
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Invalid, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }
}

impl From<String> for LeafError {
    fn from(message: String) -> Self {
        Self::internal(message)
    }
}

impl From<&str> for LeafError {
    fn from(message: &str) -> Self {
        Self::internal(message)
    }
}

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
/// `Err(msg)` -> `{"err": msg}`, `{"err": msg, "kind": "NotFound"}` for an
/// error of a kind other than `Internal`) into an owned [`RscBuf`]. A reply
/// without `kind` is an `Internal` error.
pub fn into_rsc_buf<E: Into<LeafError>>(res: Result<serde_json::Value, E>) -> RscBuf {
    let envelope = match res.map_err(Into::into) {
        Ok(val) => serde_json::json!({ "ok": val }),
        Err(LeafError {
            message,
            kind: ErrorKind::Internal,
        }) => serde_json::json!({ "err": message }),
        Err(LeafError { message, kind }) => {
            serde_json::json!({ "err": message, "kind": kind.name() })
        }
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
pub unsafe fn dispatch_raw_invocation<F, E>(
    method_ptr: *const u8,
    method_len: usize,
    args_ptr: *const u8,
    args_len: usize,
    handler: F,
) -> RscBuf
where
    F: FnOnce(&str, &[serde_json::Value]) -> Result<serde_json::Value, E>,
    E: Into<LeafError>,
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
        handler(method, &args).map_err(Into::into)
    })) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(|s| s.as_str()))
                .unwrap_or("unknown panic");
            Err(LeafError::internal(format!(
                "leaf panicked in `{method}`: {msg}"
            )))
        }
    };

    into_rsc_buf(result)
}

#[doc(hidden)]
pub fn __coerce_handler<F, E>(handler: F) -> F
where
    F: FnOnce(&str, &[serde_json::Value]) -> Result<serde_json::Value, E>,
    E: Into<LeafError>,
{
    handler
}

#[doc(hidden)]
pub fn __coerce_capabilities<F, E>(handler: F) -> F
where
    F: FnOnce(&str, &str, &[serde_json::Value]) -> Result<serde_json::Value, E>,
    E: Into<LeafError>,
{
    handler
}

#[doc(hidden)]
pub fn __no_functions(
    name: &str,
    _args: &[serde_json::Value],
) -> Result<serde_json::Value, String> {
    Err(unknown_function(name))
}

#[doc(hidden)]
pub fn __no_capabilities(
    capability: &str,
    method: &str,
    _args: &[serde_json::Value],
) -> Result<serde_json::Value, String> {
    Err(unknown_method(capability, method))
}

/// Calls the handler that the target of an invocation names. Used by
/// [`export_leaf!`].
///
/// # Safety
/// The same as for [`dispatch_raw_invocation`].
pub unsafe fn dispatch_target<F, C, FE, CE>(
    target_ptr: *const u8,
    target_len: usize,
    args_ptr: *const u8,
    args_len: usize,
    functions: F,
    capabilities: C,
) -> RscBuf
where
    F: FnOnce(&str, &[serde_json::Value]) -> Result<serde_json::Value, FE>,
    C: FnOnce(&str, &str, &[serde_json::Value]) -> Result<serde_json::Value, CE>,
    FE: Into<LeafError>,
    CE: Into<LeafError>,
{
    unsafe {
        dispatch_raw_invocation(
            target_ptr,
            target_len,
            args_ptr,
            args_len,
            |target, args| match parse_target(target) {
                Target::Function(name) => functions(name, args).map_err(Into::into),
                Target::Method { capability, method } => {
                    capabilities(capability, method, args).map_err(Into::into)
                }
            },
        )
    }
}

/// Exports the C ABI entry points of a native RustScript leaf (`cdylib`):
/// `rsc_leaf_invoke`, `rsc_leaf_free` and `rsc_leaf_interface`.
///
/// `functions` handles the plain functions of the contract by name
/// (`"slugify"`, `"query::escape"`), `capabilities` the methods of its
/// capabilities. A single closure handles the methods of a leaf that has one
/// capability, whatever the capability is called.
#[macro_export]
macro_rules! export_leaf {
    (functions: $functions:expr, capabilities: $capabilities:expr $(,)?) => {
        $crate::__export_leaf_entry_points!(
            $crate::__coerce_handler($functions),
            $crate::__coerce_capabilities($capabilities)
        );
    };
    (capabilities: $capabilities:expr, functions: $functions:expr $(,)?) => {
        $crate::export_leaf!(functions: $functions, capabilities: $capabilities);
    };
    (functions: $functions:expr $(,)?) => {
        $crate::__export_leaf_entry_points!(
            $crate::__coerce_handler($functions),
            $crate::__no_capabilities
        );
    };
    (capabilities: $capabilities:expr $(,)?) => {
        $crate::__export_leaf_entry_points!(
            $crate::__no_functions,
            $crate::__coerce_capabilities($capabilities)
        );
    };
    ($handler:expr) => {
        $crate::__export_leaf_entry_points!($crate::__no_functions, |_capability, method, args| {
            $crate::__coerce_handler($handler)(method, args)
        });
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __export_leaf_entry_points {
    ($functions:expr, $capabilities:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_interface() -> u32 {
            $crate::LEAF_INTERFACE
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_invoke(
            target_ptr: *const u8,
            target_len: usize,
            args_ptr: *const u8,
            args_len: usize,
        ) -> $crate::RscBuf {
            unsafe {
                $crate::dispatch_target(
                    target_ptr,
                    target_len,
                    args_ptr,
                    args_len,
                    $functions,
                    $capabilities,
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

    export_leaf! {
        functions: |name, args| match name {
            "echo" => Ok(args.first().cloned().unwrap_or(serde_json::Value::Null)),
            "text::upper" => Ok(serde_json::json!(
                args.first().and_then(|v| v.as_str()).unwrap_or("").to_uppercase()
            )),
            other => Err(unknown_function(other)),
        },
        capabilities: |capability, method, _args| match (capability, method) {
            ("Counter", "next") => Ok(serde_json::json!(1)),
            ("Counter", "fail") => Err(LeafError::internal("boom")),
            ("Counter", "find") => Err(LeafError::not_found("no counter")),
            _ => Err(unknown_method(capability, method).into()),
        },
    }

    fn invoke(target: &str, args: &str) -> serde_json::Value {
        let buf = rsc_leaf_invoke(target.as_ptr(), target.len(), args.as_ptr(), args.len());
        unsafe {
            let slice = std::slice::from_raw_parts(buf.ptr, buf.len);
            let parsed = serde_json::from_slice(slice).unwrap();
            rsc_leaf_free(buf);
            parsed
        }
    }

    #[test]
    fn library_reports_the_interface_of_the_sdk() {
        assert_eq!(rsc_leaf_interface(), LEAF_INTERFACE);
    }

    #[test]
    fn plain_function_is_called_by_its_name() {
        assert_eq!(
            invoke("echo", r#"["hello"]"#),
            serde_json::json!({ "ok": "hello" })
        );
    }

    #[test]
    fn plain_function_of_a_module_is_called_through_the_module() {
        assert_eq!(
            invoke("text::upper", r#"["hello"]"#),
            serde_json::json!({ "ok": "HELLO" })
        );
    }

    #[test]
    fn capability_method_is_called_with_its_capability() {
        assert_eq!(invoke("Counter.next", "[]"), serde_json::json!({ "ok": 1 }));
    }

    #[test]
    fn error_of_a_method_crosses_the_boundary() {
        assert_eq!(
            invoke("Counter.fail", "[]"),
            serde_json::json!({ "err": "boom" })
        );
    }

    #[test]
    fn error_of_another_kind_than_internal_carries_its_kind() {
        assert_eq!(
            invoke("Counter.find", "[]"),
            serde_json::json!({ "err": "no counter", "kind": "NotFound" })
        );
    }

    #[test]
    fn string_error_of_a_handler_is_internal_without_a_kind() {
        assert_eq!(
            unsafe {
                let buf = into_rsc_buf(Err::<serde_json::Value, _>("plain".to_string()));
                let parsed: serde_json::Value =
                    serde_json::from_slice(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap();
                free_rsc_buf(buf);
                parsed
            },
            serde_json::json!({ "err": "plain" })
        );
    }

    #[test]
    fn unknown_function_is_an_error_that_names_it() {
        assert_eq!(
            invoke("missing", "[]"),
            serde_json::json!({ "err": "the leaf library has no function `missing`" })
        );
    }

    #[test]
    fn unknown_method_is_an_error_that_names_it() {
        assert_eq!(
            invoke("Counter.reset", "[]"),
            serde_json::json!({ "err": "the leaf library has no method `Counter.reset`" })
        );
    }

    #[test]
    fn single_handler_form_receives_the_method_without_the_capability() {
        let target = "Slug.unique";
        let args = r#"["a"]"#;
        let buf = unsafe {
            dispatch_target(
                target.as_ptr(),
                target.len(),
                args.as_ptr(),
                args.len(),
                __no_functions,
                |_capability, method, args| {
                    __coerce_handler(|method: &str, _args: &[serde_json::Value]| {
                        Ok::<_, String>(serde_json::json!(method))
                    })(method, args)
                },
            )
        };
        let json: serde_json::Value = unsafe {
            let slice = std::slice::from_raw_parts(buf.ptr, buf.len);
            let parsed = serde_json::from_slice(slice).unwrap();
            free_rsc_buf(buf);
            parsed
        };

        assert_eq!(json, serde_json::json!({ "ok": "unique" }));
    }
}
