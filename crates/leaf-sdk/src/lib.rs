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
//!
//! # Values and the wire
//!
//! `rsc` calls a library built with this SDK through `rsc_leaf_invoke_wire`,
//! in the compact binary format of [`wire`]: `Bytes` and `String` cross as
//! raw blocks, numbers as numbers. A library built before it, which exports
//! no `rsc_leaf_wire`, is called through `rsc_leaf_invoke` with JSON, as it
//! always was.
//!
//! The handlers above take and give `serde_json::Value`; the SDK turns the
//! wire values into JSON for them, so a `Bytes` argument arrives as an array
//! of numbers. A handler that works on bytes takes [`LeafValue`] instead,
//! which holds them as they are, with `value_functions` and
//! `value_capabilities`:
//!
//! ```rust,ignore
//! use rsc_leaf_sdk::{LeafError, LeafValue};
//!
//! rsc_leaf_sdk::export_leaf! {
//!     // `pub fn checksum(data: Bytes) -> Int` and
//!     // `pub fn compress(data: Bytes) -> Result<Bytes, Error>`.
//!     value_functions: |name, args| match name {
//!         "checksum" => Ok(LeafValue::Int(sum(&args[0].as_bytes().ok_or("not bytes")?))),
//!         "compress" => match deflate(&args[0].as_bytes().ok_or("not bytes")?) {
//!             Ok(packed) => Ok(LeafValue::Bytes(packed)),
//!             Err(e) => Err(LeafError::invalid(e.to_string())),
//!         },
//!         other => Err(rsc_leaf_sdk::unknown_function(other).into()),
//!     },
//! }
//! ```
//!
//! [`LeafValue`] has the shape of the JSON that `rsc` writes for a value (a
//! struct is an `Object`, an enum without data the name of its variant), and
//! a reply is read into the return type of the contract the same way.
//! [`LeafValue::as_bytes`] borrows the bytes of a `Bytes` without a copy.
//! A leaf takes `functions` or `value_functions`, and `capabilities` or
//! `value_capabilities`.

pub use serde;
pub use serde_json;

pub mod wire;

pub use wire::{LEAF_WIRE, LeafValue};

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
    vec_into_rsc_buf(bytes)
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

/// The arguments of a call, as the entry point that received them read
/// them: JSON from `rsc_leaf_invoke`, wire values from
/// `rsc_leaf_invoke_wire`. A handler gets them in its own form.
#[doc(hidden)]
pub enum Args {
    Json(Vec<serde_json::Value>),
    Wire(Vec<LeafValue>),
}

impl Args {
    fn json(&mut self) -> &[serde_json::Value] {
        if let Args::Wire(values) = self {
            *self = Args::Json(values.iter().map(LeafValue::to_json).collect());
        }
        match self {
            Args::Json(values) => values,
            Args::Wire(_) => &[],
        }
    }

    fn values(&mut self) -> &[LeafValue] {
        if let Args::Json(values) = self {
            *self = Args::Wire(values.iter().map(LeafValue::from_json).collect());
        }
        match self {
            Args::Wire(values) => values,
            Args::Json(_) => &[],
        }
    }
}

/// The answer of a handler, in its own form.
#[doc(hidden)]
pub enum Reply {
    Json(serde_json::Value),
    Wire(LeafValue),
}

impl Reply {
    fn into_json(self) -> serde_json::Value {
        match self {
            Reply::Json(value) => value,
            Reply::Wire(value) => value.to_json(),
        }
    }

    fn into_wire(self) -> LeafValue {
        match self {
            Reply::Json(value) => LeafValue::from_json(&value),
            Reply::Wire(value) => value,
        }
    }
}

/// One part of what [`export_leaf!`] exports: the plain functions or the
/// capabilities of the leaf, over JSON or over wire values. `None` for a
/// target that is not of its kind.
#[doc(hidden)]
pub trait LeafPart {
    fn call(self, target: Target<'_>, args: &mut Args) -> Option<Result<Reply, LeafError>>;
}

#[doc(hidden)]
pub struct NoPart;

impl LeafPart for NoPart {
    fn call(self, _target: Target<'_>, _args: &mut Args) -> Option<Result<Reply, LeafError>> {
        None
    }
}

#[doc(hidden)]
pub struct JsonFunctions<F>(pub F);

impl<F, E> LeafPart for JsonFunctions<F>
where
    F: FnOnce(&str, &[serde_json::Value]) -> Result<serde_json::Value, E>,
    E: Into<LeafError>,
{
    fn call(self, target: Target<'_>, args: &mut Args) -> Option<Result<Reply, LeafError>> {
        let Target::Function(name) = target else {
            return None;
        };
        Some(
            (self.0)(name, args.json())
                .map(Reply::Json)
                .map_err(Into::into),
        )
    }
}

#[doc(hidden)]
pub struct JsonCapabilities<F>(pub F);

impl<F, E> LeafPart for JsonCapabilities<F>
where
    F: FnOnce(&str, &str, &[serde_json::Value]) -> Result<serde_json::Value, E>,
    E: Into<LeafError>,
{
    fn call(self, target: Target<'_>, args: &mut Args) -> Option<Result<Reply, LeafError>> {
        let Target::Method { capability, method } = target else {
            return None;
        };
        Some(
            (self.0)(capability, method, args.json())
                .map(Reply::Json)
                .map_err(Into::into),
        )
    }
}

#[doc(hidden)]
pub struct ValueFunctions<F>(pub F);

impl<F, E> LeafPart for ValueFunctions<F>
where
    F: FnOnce(&str, &[LeafValue]) -> Result<LeafValue, E>,
    E: Into<LeafError>,
{
    fn call(self, target: Target<'_>, args: &mut Args) -> Option<Result<Reply, LeafError>> {
        let Target::Function(name) = target else {
            return None;
        };
        Some(
            (self.0)(name, args.values())
                .map(Reply::Wire)
                .map_err(Into::into),
        )
    }
}

#[doc(hidden)]
pub struct ValueCapabilities<F>(pub F);

impl<F, E> LeafPart for ValueCapabilities<F>
where
    F: FnOnce(&str, &str, &[LeafValue]) -> Result<LeafValue, E>,
    E: Into<LeafError>,
{
    fn call(self, target: Target<'_>, args: &mut Args) -> Option<Result<Reply, LeafError>> {
        let Target::Method { capability, method } = target else {
            return None;
        };
        Some(
            (self.0)(capability, method, args.values())
                .map(Reply::Wire)
                .map_err(Into::into),
        )
    }
}

#[doc(hidden)]
pub fn __coerce_value_functions<F, E>(handler: F) -> F
where
    F: FnOnce(&str, &[LeafValue]) -> Result<LeafValue, E>,
    E: Into<LeafError>,
{
    handler
}

#[doc(hidden)]
pub fn __coerce_value_capabilities<F, E>(handler: F) -> F
where
    F: FnOnce(&str, &str, &[LeafValue]) -> Result<LeafValue, E>,
    E: Into<LeafError>,
{
    handler
}

/// The target of a call as text, or the error to answer.
///
/// # Safety
/// `ptr` must point to `len` readable bytes when `len > 0`.
unsafe fn target_text<'a>(ptr: *const u8, len: usize) -> Result<&'a str, LeafError> {
    let bytes = if len == 0 {
        &[][..]
    } else if ptr.is_null() {
        return Err(LeafError::internal("null method pointer"));
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    };
    std::str::from_utf8(bytes).map_err(|_| LeafError::internal("method name is not valid UTF-8"))
}

/// The arguments of a call as bytes, or the error to answer.
///
/// # Safety
/// `ptr` must point to `len` readable bytes when `len > 0`.
unsafe fn arg_bytes<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], LeafError> {
    if len == 0 {
        Ok(&[])
    } else if ptr.is_null() {
        Err(LeafError::internal("null args pointer"))
    } else {
        Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
    }
}

/// Calls the part of the leaf that handles `target`, and turns a panic of a
/// handler into an error.
fn call_parts<A: LeafPart, B: LeafPart>(
    target: &str,
    args: &mut Args,
    first: A,
    second: B,
) -> Result<Reply, LeafError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let parsed = parse_target(target);
        if let Some(reply) = first.call(parsed, args) {
            return reply;
        }
        if let Some(reply) = second.call(parsed, args) {
            return reply;
        }
        Err(LeafError::internal(match parsed {
            Target::Function(name) => unknown_function(name),
            Target::Method { capability, method } => unknown_method(capability, method),
        }))
    })) {
        Ok(reply) => reply,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(|s| s.as_str()))
                .unwrap_or("unknown panic");
            Err(LeafError::internal(format!(
                "leaf panicked in `{target}`: {msg}"
            )))
        }
    }
}

/// `rsc_leaf_invoke` of [`export_leaf!`]: arguments and reply as JSON, for
/// an `rsc` that does not speak the wire format.
///
/// # Safety
/// The same as for [`dispatch_raw_invocation`].
#[doc(hidden)]
pub unsafe fn dispatch_json_parts<A: LeafPart, B: LeafPart>(
    target_ptr: *const u8,
    target_len: usize,
    args_ptr: *const u8,
    args_len: usize,
    first: A,
    second: B,
) -> RscBuf {
    let reply = (|| {
        let target = unsafe { target_text(target_ptr, target_len) }?;
        let bytes = unsafe { arg_bytes(args_ptr, args_len) }?;
        let args = if bytes.is_empty() {
            Vec::new()
        } else {
            serde_json::from_slice(bytes)
                .map_err(|e| LeafError::internal(format!("invalid JSON argument array: {e}")))?
        };
        call_parts(target, &mut Args::Json(args), first, second).map(Reply::into_json)
    })();
    into_rsc_buf(reply)
}

/// `rsc_leaf_invoke_wire` of [`export_leaf!`]: arguments and reply in the
/// wire format of [`wire`].
///
/// # Safety
/// The same as for [`dispatch_raw_invocation`].
#[doc(hidden)]
pub unsafe fn dispatch_wire_parts<A: LeafPart, B: LeafPart>(
    target_ptr: *const u8,
    target_len: usize,
    args_ptr: *const u8,
    args_len: usize,
    first: A,
    second: B,
) -> RscBuf {
    let reply = (|| {
        let target = unsafe { target_text(target_ptr, target_len) }?;
        let bytes = unsafe { arg_bytes(args_ptr, args_len) }?;
        let args = wire::decode_args(bytes)
            .map_err(|e| LeafError::internal(format!("invalid wire argument list: {e}")))?;
        call_parts(target, &mut Args::Wire(args), first, second).map(Reply::into_wire)
    })();
    vec_into_rsc_buf(wire::encode_reply(&reply))
}

/// Hands `bytes` to `rsc` as an [`RscBuf`], freed with [`free_rsc_buf`].
pub fn vec_into_rsc_buf(bytes: Vec<u8>) -> RscBuf {
    let mut buf = ManuallyDrop::new(bytes);
    RscBuf {
        ptr: buf.as_mut_ptr(),
        len: buf.len(),
        cap: buf.capacity(),
    }
}

/// Exports the C ABI entry points of a native RustScript leaf (`cdylib`):
/// `rsc_leaf_invoke`, `rsc_leaf_invoke_wire`, `rsc_leaf_free`,
/// `rsc_leaf_interface` and `rsc_leaf_wire`.
///
/// `functions` handles the plain functions of the contract by name
/// (`"slugify"`, `"query::escape"`), `capabilities` the methods of its
/// capabilities, both over `serde_json::Value`. `value_functions` and
/// `value_capabilities` do the same over [`LeafValue`], which holds `Bytes`
/// as they are; a leaf takes one of each pair. A single closure handles the
/// methods of a leaf that has one capability, whatever the capability is
/// called.
#[macro_export]
macro_rules! export_leaf {
    ($first_key:ident : $first:expr, $second_key:ident : $second:expr $(,)?) => {
        $crate::__export_leaf_entry_points!(
            $crate::__leaf_part!($first_key, $first),
            $crate::__leaf_part!($second_key, $second)
        );
    };
    ($key:ident : $part:expr $(,)?) => {
        $crate::__export_leaf_entry_points!($crate::__leaf_part!($key, $part), $crate::NoPart);
    };
    ($handler:expr) => {
        $crate::__export_leaf_entry_points!(
            $crate::JsonCapabilities(
                |_capability: &str, method: &str, args: &[$crate::serde_json::Value]| {
                    $crate::__coerce_handler($handler)(method, args)
                }
            ),
            $crate::NoPart
        );
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __leaf_part {
    (functions, $handler:expr) => {
        $crate::JsonFunctions($crate::__coerce_handler($handler))
    };
    (capabilities, $handler:expr) => {
        $crate::JsonCapabilities($crate::__coerce_capabilities($handler))
    };
    (value_functions, $handler:expr) => {
        $crate::ValueFunctions($crate::__coerce_value_functions($handler))
    };
    (value_capabilities, $handler:expr) => {
        $crate::ValueCapabilities($crate::__coerce_value_capabilities($handler))
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __export_leaf_entry_points {
    ($first:expr, $second:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_interface() -> u32 {
            $crate::LEAF_INTERFACE
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_wire() -> u32 {
            $crate::LEAF_WIRE
        }

        // The pointers come from `rsc`, which keeps them valid for the call.
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_invoke(
            target_ptr: *const u8,
            target_len: usize,
            args_ptr: *const u8,
            args_len: usize,
        ) -> $crate::RscBuf {
            unsafe {
                $crate::dispatch_json_parts(
                    target_ptr, target_len, args_ptr, args_len, $first, $second,
                )
            }
        }

        // The pointers come from `rsc`, which keeps them valid for the call.
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        #[unsafe(no_mangle)]
        pub extern "C" fn rsc_leaf_invoke_wire(
            target_ptr: *const u8,
            target_len: usize,
            args_ptr: *const u8,
            args_len: usize,
        ) -> $crate::RscBuf {
            unsafe {
                $crate::dispatch_wire_parts(
                    target_ptr, target_len, args_ptr, args_len, $first, $second,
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

    fn invoke_wire(target: &str, args: &[LeafValue]) -> Result<LeafValue, LeafError> {
        let args = wire::encode_args(args);
        let buf = rsc_leaf_invoke_wire(target.as_ptr(), target.len(), args.as_ptr(), args.len());
        unsafe {
            let reply = wire::decode_reply(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap();
            rsc_leaf_free(buf);
            reply
        }
    }

    fn value_part()
    -> ValueFunctions<impl FnOnce(&str, &[LeafValue]) -> Result<LeafValue, LeafError>> {
        ValueFunctions(__coerce_value_functions(
            |name, args: &[LeafValue]| match name {
                "reverse" => {
                    let mut data = args[0].as_bytes().ok_or("not bytes")?.into_owned();
                    data.reverse();
                    Ok(LeafValue::Bytes(data))
                }
                "find" => Err(LeafError::not_found("no such thing")),
                other => Err(unknown_function(other).into()),
            },
        ))
    }

    fn call_value_part_over_wire(target: &str, args: &[LeafValue]) -> Result<LeafValue, LeafError> {
        let args = wire::encode_args(args);
        let buf = unsafe {
            dispatch_wire_parts(
                target.as_ptr(),
                target.len(),
                args.as_ptr(),
                args.len(),
                value_part(),
                NoPart,
            )
        };
        unsafe {
            let reply = wire::decode_reply(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap();
            free_rsc_buf(buf);
            reply
        }
    }

    #[test]
    fn library_reports_the_wire_format_of_the_sdk() {
        assert_eq!(rsc_leaf_wire(), LEAF_WIRE);
    }

    #[test]
    fn json_handler_called_over_the_wire_gets_and_gives_json() {
        assert_eq!(
            invoke_wire("echo", &[LeafValue::Bytes(vec![1, 2])]),
            Ok(LeafValue::List(vec![LeafValue::Int(1), LeafValue::Int(2)]))
        );
    }

    #[test]
    fn error_over_the_wire_carries_its_kind() {
        assert_eq!(
            invoke_wire("Counter.find", &[]),
            Err(LeafError::not_found("no counter"))
        );
    }

    #[test]
    fn unknown_method_over_the_wire_is_an_error_that_names_it() {
        assert_eq!(
            invoke_wire("Counter.reset", &[]),
            Err(LeafError::internal(
                "the leaf library has no method `Counter.reset`"
            ))
        );
    }

    #[test]
    fn value_handler_gets_and_gives_bytes_as_they_are() {
        assert_eq!(
            call_value_part_over_wire("reverse", &[LeafValue::Bytes(vec![1, 2, 3])]),
            Ok(LeafValue::Bytes(vec![3, 2, 1]))
        );
    }

    #[test]
    fn value_handler_error_keeps_its_kind() {
        assert_eq!(
            call_value_part_over_wire("find", &[]),
            Err(LeafError::not_found("no such thing"))
        );
    }

    #[test]
    fn value_handler_called_through_json_reads_bytes_from_numbers() {
        let target = "reverse";
        let args = "[[1,2,3]]";
        let buf = unsafe {
            dispatch_json_parts(
                target.as_ptr(),
                target.len(),
                args.as_ptr(),
                args.len(),
                value_part(),
                NoPart,
            )
        };
        let json: serde_json::Value = unsafe {
            let parsed =
                serde_json::from_slice(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap();
            free_rsc_buf(buf);
            parsed
        };

        assert_eq!(json, serde_json::json!({ "ok": [3, 2, 1] }));
    }

    #[test]
    fn panic_of_a_handler_over_the_wire_is_an_internal_error() {
        let target = "boom";
        let args = wire::encode_args(&[]);
        let buf = unsafe {
            dispatch_wire_parts(
                target.as_ptr(),
                target.len(),
                args.as_ptr(),
                args.len(),
                ValueFunctions(__coerce_value_functions(
                    |_name, _args: &[LeafValue]| -> Result<LeafValue, String> { panic!("kaputt") },
                )),
                NoPart,
            )
        };
        let reply = unsafe {
            let reply = wire::decode_reply(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap();
            free_rsc_buf(buf);
            reply
        };

        assert_eq!(
            reply,
            Err(LeafError::internal("leaf panicked in `boom`: kaputt"))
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
