//! Typed JSON decoder (`json::decode<T>`) & dynamic JSON parser (`json::parse`).

use std::sync::Arc;

use rsc_diagnostics::{
    JSON_PATCH, JSON_PATCH_ABSENT, JSON_PATCH_NULL, JSON_PATCH_SET, display_name, is_json_patch,
};
use rsc_ir::{Decimal, Ty};
use rsc_leaf_sdk::LeafValue;
use rsc_typeck::VariantInfo;
use rsc_vm::{
    BigInt, CapabilityCallCtx, CompiledProgram, EnumData, EnumVal, FieldDefaults, StructVal, Value,
    parse_big_int,
};

/// Handles `json::decode<T>` and `json::parse` VM builtin extension calls.
pub fn handle_json_builtin(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match (ctx.cap, ctx.method) {
        ("Json", "decode") => {
            let Some(Value::String(raw)) = args.first() else {
                return Err("json::decode expects a String argument".into());
            };
            let parsed: serde_json::Value = match serde_json::from_str(raw) {
                Ok(v) => v,
                Err(e) => return Ok(invalid(format!("invalid JSON: {e}"))),
            };
            let Some(target_ty) = ctx.type_arg else {
                return Ok(ok_val(json_to_dynamic_value(&parsed)));
            };
            match json_value_to_rsc(&parsed, target_ty, ctx.program, ctx.field_defaults) {
                Ok(v) => Ok(ok_val(v)),
                Err(e) => Ok(invalid(e)),
            }
        }
        ("Json", "parse") => {
            let Some(Value::String(raw)) = args.first() else {
                return Err("json::parse expects a String argument".into());
            };
            match serde_json::from_str::<serde_json::Value>(raw) {
                Ok(v) => Ok(ok_val(json_to_dynamic_value(&v))),
                Err(e) => Ok(err_string(format!("invalid JSON: {e}"))),
            }
        }
        (cap, method) => Err(format!("unknown builtin `{cap}.{method}`")),
    }
}

fn ok_val(val: Value) -> Value {
    Value::Result {
        is_ok: true,
        val: Box::new(val),
    }
}

fn err_string(msg: String) -> Value {
    crate::std_error_result(msg)
}

/// What `json::decode` returns for a text that is not the type it asks for:
/// the error of whoever sent the text.
fn invalid(msg: String) -> Value {
    crate::std_error_result_of_kind(msg, rsc_vm::ERROR_KIND_INVALID)
}

/// Converts any `serde_json::Value` into the dynamic `Json` enum value
/// (`Json::Null`, `Json::Bool`, `Json::Number`, `Json::Str`, `Json::Arr`, `Json::Obj`).
/// A whole number that fits an `Int` is held as an `Int`, any other as a `Float`.
pub fn json_to_dynamic_value(val: &serde_json::Value) -> Value {
    dynamic_value(val)
}

fn dynamic_value<N: Node>(val: &N) -> Value {
    let (variant, data) = match val.view() {
        View::Null => ("Null", EnumData::Unit),
        View::Bool(b) => ("Bool", EnumData::Tuple(vec![Value::Bool(b)])),
        View::Number(n) => {
            let number = match n.as_i64() {
                Some(whole) => Value::Int(whole),
                None => Value::Float(n.as_f64().unwrap_or(0.0)),
            };
            ("Number", EnumData::Tuple(vec![number]))
        }
        View::Str(s) => (
            "Str",
            EnumData::Tuple(vec![Value::String(Arc::new(s.to_string()))]),
        ),
        View::Bytes(bytes) => {
            let items = bytes
                .iter()
                .map(|&byte| {
                    Value::Enum(Arc::new(EnumVal {
                        enum_name: "Json".to_string(),
                        variant: "Number".to_string(),
                        data: EnumData::Tuple(vec![Value::Int(i64::from(byte))]),
                    }))
                })
                .collect();
            ("Arr", EnumData::Tuple(vec![Value::List(Arc::new(items))]))
        }
        View::Array(arr) => {
            let items = arr.iter().map(dynamic_value).collect();
            ("Arr", EnumData::Tuple(vec![Value::List(Arc::new(items))]))
        }
        View::Object => {
            let entries = val
                .entries()
                .into_iter()
                .map(|(k, v)| (Value::String(Arc::new(k.to_string())), dynamic_value(v)))
                .collect();
            ("Obj", EnumData::Tuple(vec![Value::Map(Arc::new(entries))]))
        }
    };
    Value::Enum(Arc::new(EnumVal {
        enum_name: "Json".to_string(),
        variant: variant.to_string(),
        data,
    }))
}

/// A number of a decoded value: one of JSON, or of the wire of a leaf.
pub enum Num<'a> {
    Json(&'a serde_json::Number),
    Int(i64),
    UInt(u64),
    Float(f64),
}

impl Num<'_> {
    fn as_i64(&self) -> Option<i64> {
        match self {
            Num::Json(n) => n.as_i64(),
            Num::Int(n) => Some(*n),
            Num::UInt(n) => i64::try_from(*n).ok(),
            Num::Float(_) => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            Num::Json(n) => n.as_u64(),
            Num::Int(n) => u64::try_from(*n).ok(),
            Num::UInt(n) => Some(*n),
            Num::Float(_) => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Num::Json(n) => n.as_f64(),
            Num::Int(n) => Some(*n as f64),
            Num::UInt(n) => Some(*n as f64),
            Num::Float(n) => Some(*n),
        }
    }
}

/// A number as JSON writes it.
impl std::fmt::Display for Num<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Num::Json(n) => write!(f, "{n}"),
            Num::Int(n) => write!(f, "{n}"),
            Num::UInt(n) => write!(f, "{n}"),
            Num::Float(n) => match serde_json::Number::from_f64(*n) {
                Some(number) => write!(f, "{number}"),
                None => write!(f, "{n}"),
            },
        }
    }
}

/// What a decoded value is, as far as the typed decoder asks.
pub enum View<'a, N> {
    Null,
    Bool(bool),
    Number(Num<'a>),
    Str(&'a str),
    /// Raw bytes, which only the wire of a leaf has.
    Bytes(&'a [u8]),
    Array(&'a [N]),
    Object,
}

/// A decoded value that the typed decoder reads into a RustScript value:
/// parsed JSON, or a value that a leaf library sent over the wire.
pub trait Node: Sized {
    fn view(&self) -> View<'_, Self>;
    /// The value of the field `key` of an object.
    fn get(&self, key: &str) -> Option<&Self>;
    /// The fields of an object, in order.
    fn entries(&self) -> Vec<(&str, &Self)>;
    /// The value as an error message shows it.
    fn shown(&self) -> String;

    fn as_str(&self) -> Option<&str> {
        match self.view() {
            View::Str(s) => Some(s),
            _ => None,
        }
    }
}

impl Node for serde_json::Value {
    fn view(&self) -> View<'_, Self> {
        match self {
            serde_json::Value::Null => View::Null,
            serde_json::Value::Bool(b) => View::Bool(*b),
            serde_json::Value::Number(n) => View::Number(Num::Json(n)),
            serde_json::Value::String(s) => View::Str(s),
            serde_json::Value::Array(items) => View::Array(items),
            serde_json::Value::Object(_) => View::Object,
        }
    }

    fn get(&self, key: &str) -> Option<&Self> {
        serde_json::Value::get(self, key)
    }

    fn entries(&self) -> Vec<(&str, &Self)> {
        match self {
            serde_json::Value::Object(fields) => {
                fields.iter().map(|(k, v)| (k.as_str(), v)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn shown(&self) -> String {
        self.to_string()
    }
}

impl Node for LeafValue {
    fn view(&self) -> View<'_, Self> {
        match self {
            LeafValue::Null => View::Null,
            LeafValue::Bool(b) => View::Bool(*b),
            LeafValue::Int(n) => View::Number(Num::Int(*n)),
            LeafValue::UInt(n) => View::Number(Num::UInt(*n)),
            LeafValue::Float(n) => View::Number(Num::Float(*n)),
            LeafValue::String(s) => View::Str(s),
            LeafValue::Bytes(b) => View::Bytes(b),
            LeafValue::List(items) => View::Array(items),
            LeafValue::Object(_) => View::Object,
        }
    }

    fn get(&self, key: &str) -> Option<&Self> {
        LeafValue::get(self, key)
    }

    fn entries(&self) -> Vec<(&str, &Self)> {
        match self {
            LeafValue::Object(fields) => fields.iter().map(|(k, v)| (k.as_str(), v)).collect(),
            _ => Vec::new(),
        }
    }

    fn shown(&self) -> String {
        self.to_json().to_string()
    }
}

/// Reads a value that a leaf library sent over the wire into `ty`, the way
/// [`json_value_to_rsc`] reads JSON.
pub fn leaf_value_to_rsc(
    val: &LeafValue,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, String> {
    decode_value(val, ty, program, defaults).map_err(DecodeError::render)
}

/// Converts a `serde_json::Value` into a strongly-typed RustScript `Value` guided by `ty`
/// and the struct/enum metadata in `program`.
pub fn json_value_to_rsc(
    val: &serde_json::Value,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, String> {
    decode_value(val, ty, program, defaults).map_err(DecodeError::render)
}

/// One step from a JSON value into one of its parts.
enum Step {
    Field(String),
    Index(usize),
    Key(String),
}

enum Problem {
    Missing,
    Wrong(String),
}

/// A decode failure and the path to the value it is about; the path is
/// gathered on the way out, so its innermost step comes first.
struct DecodeError {
    path: Vec<Step>,
    problem: Problem,
}

impl DecodeError {
    fn missing(field: &str) -> Self {
        Self {
            path: vec![Step::Field(field.to_string())],
            problem: Problem::Missing,
        }
    }

    fn at(mut self, step: Step) -> Self {
        self.path.push(step);
        self
    }

    fn render(self) -> String {
        let mut path = String::new();
        for step in self.path.iter().rev() {
            match step {
                Step::Field(name) if path.is_empty() => path.push_str(name),
                Step::Field(name) => {
                    path.push('.');
                    path.push_str(name);
                }
                Step::Index(index) => path.push_str(&format!("[{index}]")),
                Step::Key(key) => {
                    path.push_str(&format!("[{}]", serde_json::Value::from(key.as_str())))
                }
            }
        }
        match self.problem {
            Problem::Missing => format!("field `{path}` is missing"),
            Problem::Wrong(message) if path.is_empty() => message,
            Problem::Wrong(message) => format!("field `{path}`: {message}"),
        }
    }
}

impl From<String> for DecodeError {
    fn from(message: String) -> Self {
        Self {
            path: Vec::new(),
            problem: Problem::Wrong(message),
        }
    }
}

fn decode_value<N: Node>(
    val: &N,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    if let Some(inner) = patch_inner(ty, program) {
        let patch = match val.view() {
            View::Null => patch_value(JSON_PATCH_NULL, EnumData::Unit),
            _ => patch_value(
                JSON_PATCH_SET,
                EnumData::Tuple(vec![decode_value(val, inner, program, defaults)?]),
            ),
        };
        return Ok(patch);
    }
    match ty {
        Ty::List(_)
        | Ty::Tuple(_)
        | Ty::Map(..)
        | Ty::Result(..)
        | Ty::Option(_)
        | Ty::Struct { .. }
        | Ty::Enum { .. } => decode_container(val, ty, program, defaults),
        _ => Ok(decode_scalar(val, ty)?),
    }
}

/// The `T` of `ty` when `ty` is the `Patch<T>` of `std/json`.
fn patch_inner<'a>(ty: &'a Ty, program: &CompiledProgram) -> Option<&'a Ty> {
    let Ty::Enum { name, args } = ty else {
        return None;
    };
    let def = program.enums.get(name)?;
    match args.as_slice() {
        [inner] if is_json_patch(name, &def.variant_order) => Some(inner),
        _ => None,
    }
}

fn patch_value(variant: &str, data: EnumData) -> Value {
    Value::Enum(Arc::new(EnumVal {
        enum_name: JSON_PATCH.to_string(),
        variant: variant.to_string(),
        data,
    }))
}

/// The value of a field that the JSON object does not have: `Absent` for a
/// `Patch<T>`, else the declared default under `key`, else `None` for a `T?`.
fn absent_field(
    ty: &Ty,
    key: (String, String),
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Option<Value> {
    if patch_inner(ty, program).is_some() {
        Some(patch_value(JSON_PATCH_ABSENT, EnumData::Unit))
    } else if let Some(default) = defaults.get(&key) {
        Some(default.clone())
    } else if matches!(ty, Ty::Option(_)) {
        Some(Value::Option(None))
    } else {
        None
    }
}

fn decode_scalar<N: Node>(val: &N, ty: &Ty) -> Result<Value, String> {
    let view = val.view();
    let other = || val.shown();
    match ty {
        Ty::Unit => match view {
            View::Null => Ok(Value::Unit),
            _ => Err(format!("expected null for `()`, got {}", other())),
        },
        Ty::Bool => match view {
            View::Bool(b) => Ok(Value::Bool(b)),
            _ => Err(format!("expected Bool, got {}", other())),
        },
        Ty::Int => match view {
            View::Number(n) => n
                .as_i64()
                .map(Value::Int)
                .ok_or_else(|| format!("expected Int, got {n}")),
            _ => Err(format!("expected Int, got {}", other())),
        },
        Ty::Float => match view {
            View::Number(n) => n
                .as_f64()
                .map(Value::Float)
                .ok_or_else(|| format!("expected Float, got {n}")),
            _ => Err(format!("expected Float, got {}", other())),
        },
        Ty::Decimal => match view {
            View::Str(s) => Decimal::parse(s)
                .map(Value::Decimal)
                .ok_or_else(|| format!("invalid Decimal string `{s}`")),
            View::Number(n) => Decimal::parse(&n.to_string())
                .map(Value::Decimal)
                .ok_or_else(|| format!("invalid Decimal number `{n}`")),
            _ => Err(format!(
                "expected Decimal string or number, got {}",
                other()
            )),
        },
        Ty::BigInt => match view {
            View::Str(s) => parse_big_int(s)
                .map(|n| Value::BigInt(Arc::new(n)))
                .ok_or_else(|| format!("invalid BigInt string `{s}`")),
            View::Number(n) => n
                .as_i64()
                .map(BigInt::from)
                .or_else(|| n.as_u64().map(BigInt::from))
                .map(|n| Value::BigInt(Arc::new(n)))
                .ok_or_else(|| {
                    format!("expected a whole number for BigInt, got {n}; a number beyond 64 bits is written as a JSON string")
                }),
            _ => Err(format!("expected BigInt string or number, got {}", other())),
        },
        Ty::String => match view {
            View::Str(s) => Ok(Value::String(Arc::new(s.to_string()))),
            _ => Err(format!("expected String, got {}", other())),
        },
        Ty::Bytes => match view {
            View::Bytes(bytes) => Ok(Value::Bytes(Arc::new(bytes.to_vec()))),
            View::Array(arr) => {
                let mut bytes = Vec::with_capacity(arr.len());
                for item in arr {
                    let b = match item.view() {
                        View::Number(n) => n.as_u64().and_then(|n| u8::try_from(n).ok()),
                        _ => None,
                    }
                    .ok_or_else(|| format!("expected byte 0..=255, got {}", item.shown()))?;
                    bytes.push(b);
                }
                Ok(Value::Bytes(Arc::new(bytes)))
            }
            View::Str(s) => Ok(Value::Bytes(Arc::new(s.as_bytes().to_vec()))),
            _ => Err(format!("expected Bytes array or string, got {}", other())),
        },
        Ty::DateTime => match view {
            View::Str(s) => parse_iso_instant(s)
                .map(Value::DateTime)
                .ok_or_else(|| format!("invalid ISO-8601 DateTime string `{s}`")),
            View::Number(n) => n
                .as_i64()
                .map(instant_of_unix)
                .ok_or_else(|| format!("invalid unix timestamp `{n}`")),
            _ => Err(format!(
                "expected DateTime ISO string or unix int, got {}",
                other()
            )),
        },
        Ty::Duration => match view {
            View::Str(s) => rsc_vm::time::parse_duration(s)
                .map(Value::Duration)
                .ok_or_else(|| {
                    format!("invalid Duration `{s}`, expected such as `1h30m` or `250ms`")
                }),
            _ => Err(format!(
                "expected Duration string such as `1h30m`, got {}",
                other()
            )),
        },
        Ty::Date => match view {
            View::Str(s) => parse_ymd(s)
                .and_then(|(year, month, day)| rsc_vm::time::date_from_parts(year, month, day))
                .map(Value::Date)
                .ok_or_else(|| format!("invalid Date `{s}`, expected `YYYY-MM-DD`")),
            _ => Err(format!("expected Date string `YYYY-MM-DD`, got {}", other())),
        },
        Ty::Zone => match view {
            View::Str(s) => rsc_vm::time::zone_named(s).map(Value::Zone).ok_or_else(|| {
                format!("unknown time zone `{s}`, expected such as `Europe/Berlin`")
            }),
            _ => Err(format!(
                "expected time zone name such as `Europe/Berlin`, got {}",
                other()
            )),
        },
        Ty::Json | Ty::Dynamic => Ok(dynamic_value(val)),
        other => Err(format!(
            "cannot decode JSON into unsupported type `{}`",
            other.display()
        )),
    }
}

fn decode_container<N: Node>(
    val: &N,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    match ty {
        Ty::Option(inner) => match val.view() {
            View::Null => Ok(Value::Option(None)),
            _ => Ok(Value::Option(Some(Box::new(decode_value(
                val, inner, program, defaults,
            )?)))),
        },
        Ty::List(inner) => match val.view() {
            View::Array(arr) => {
                let mut out = Vec::with_capacity(arr.len());
                for (index, item) in arr.iter().enumerate() {
                    out.push(
                        decode_value(item, inner, program, defaults)
                            .map_err(|e| e.at(Step::Index(index)))?,
                    );
                }
                Ok(Value::List(Arc::new(out)))
            }
            View::Bytes(bytes) if matches!(inner.as_ref(), Ty::Int) => Ok(Value::List(Arc::new(
                bytes
                    .iter()
                    .map(|&byte| Value::Int(i64::from(byte)))
                    .collect(),
            ))),
            _ => Err(format!("expected JSON array for List, got {}", val.shown()).into()),
        },
        Ty::Tuple(elems) => match val.view() {
            View::Array(arr) if arr.len() == elems.len() => {
                let mut out = Vec::with_capacity(elems.len());
                for (index, (item, elem_ty)) in arr.iter().zip(elems.iter()).enumerate() {
                    out.push(
                        decode_value(item, elem_ty, program, defaults)
                            .map_err(|e| e.at(Step::Index(index)))?,
                    );
                }
                Ok(Value::Tuple(Arc::new(out)))
            }
            View::Array(arr) => Err(format!(
                "expected tuple of length {}, got array of length {}",
                elems.len(),
                arr.len()
            )
            .into()),
            _ => Err(format!("expected JSON array for tuple, got {}", val.shown()).into()),
        },
        Ty::Map(k_ty, v_ty) => match val.view() {
            View::Object => {
                let fields = val.entries();
                let mut entries = Vec::with_capacity(fields.len());
                for (k, v) in fields {
                    let key_val = parse_map_key(k, k_ty)?;
                    let val_rsc = decode_value(v, v_ty, program, defaults)
                        .map_err(|e| e.at(Step::Key(k.to_string())))?;
                    entries.push((key_val, val_rsc));
                }
                Ok(Value::Map(Arc::new(rsc_vm::map_keeping_first(entries))))
            }
            _ => Err(format!("expected JSON object for Map, got {}", val.shown()).into()),
        },
        Ty::Result(ok_ty, err_ty) => match val.view() {
            View::Object => {
                let tag = val
                    .get("type")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "expected `type` tag on Result JSON".to_string())?;
                let inner_val = val
                    .get("value")
                    .ok_or_else(|| "expected `value` field on Result JSON".to_string())?;
                match tag {
                    "Ok" => Ok(Value::Result {
                        is_ok: true,
                        val: Box::new(
                            decode_value(inner_val, ok_ty, program, defaults)
                                .map_err(|e| e.at(Step::Field("value".into())))?,
                        ),
                    }),
                    "Err" => Ok(Value::Result {
                        is_ok: false,
                        val: Box::new(
                            decode_value(inner_val, err_ty, program, defaults)
                                .map_err(|e| e.at(Step::Field("value".into())))?,
                        ),
                    }),
                    other => Err(format!("invalid Result tag `{other}`").into()),
                }
            }
            _ => Err(format!("expected JSON object for Result, got {}", val.shown()).into()),
        },
        Ty::Struct { name, .. } => decode_struct(val, name, program, defaults),
        Ty::Enum { name, .. } => decode_enum(val, name, program, defaults),
        other => Err(format!(
            "cannot decode JSON into unsupported type `{}`",
            other.display()
        )
        .into()),
    }
}

fn parse_map_key(raw: &str, k_ty: &Ty) -> Result<Value, String> {
    match k_ty {
        Ty::String => Ok(Value::String(Arc::new(raw.to_string()))),
        Ty::Int => raw
            .parse::<i64>()
            .map(Value::Int)
            .map_err(|_| format!("invalid Int map key `{raw}`")),
        Ty::Decimal => Decimal::parse(raw)
            .map(Value::Decimal)
            .ok_or_else(|| format!("invalid Decimal map key `{raw}`")),
        Ty::BigInt => parse_big_int(raw)
            .map(|n| Value::BigInt(Arc::new(n)))
            .ok_or_else(|| format!("invalid BigInt map key `{raw}`")),
        Ty::Bool => raw
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| format!("invalid Bool map key `{raw}`")),
        other => Err(format!("unsupported Map key type `{}`", other.display())),
    }
}

fn decode_struct<N: Node>(
    val: &N,
    name: &str,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    let shown = display_name(name);
    let Some(struct_def) = program.structs.get(name) else {
        return Err(format!("unknown struct `{shown}`").into());
    };
    let View::Object = val.view() else {
        return Err(format!(
            "expected JSON object for struct `{shown}`, got {}",
            val.shown()
        )
        .into());
    };

    let mut fields = Vec::with_capacity(struct_def.fields.len());
    for f in &struct_def.fields {
        let fv = if let Some(json_v) = val.get(&f.name) {
            decode_value(json_v, &f.ty, program, defaults)
                .map_err(|e| e.at(Step::Field(f.name.clone())))?
        } else if let Some(absent) =
            absent_field(&f.ty, (name.to_string(), f.name.clone()), program, defaults)
        {
            absent
        } else {
            return Err(DecodeError::missing(&f.name));
        };
        fields.push((f.name.clone(), fv));
    }

    Ok(Value::Struct(Arc::new(StructVal {
        name: name.to_string(),
        fields,
    })))
}

fn decode_enum<N: Node>(
    val: &N,
    name: &str,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    if let Some(def) = crate::unit_enum(name, program) {
        let shown = match val.as_str() {
            Some(text) => text.to_string(),
            None => val.shown(),
        };
        return Ok(crate::unit_enum_from_text(def, val.as_str(), &shown, None)?);
    }
    let shown = display_name(name);
    let Some(enum_def) = program.enums.get(name) else {
        return Err(format!("unknown enum `{shown}`").into());
    };
    let View::Object = val.view() else {
        return Err(format!(
            "expected JSON object with `\"type\"` tag for enum `{shown}`, got {}",
            val.shown()
        )
        .into());
    };
    let variant = val
        .get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("missing `\"type\"` discriminator for enum `{shown}`"))?;

    let Some(v_info) = enum_def.variants.get(variant) else {
        return Err(format!("enum `{shown}` has no variant `{variant}`").into());
    };

    let data = match v_info {
        VariantInfo::Unit => EnumData::Unit,
        VariantInfo::Tuple(tys) => {
            let raw_val = val.get("value").ok_or_else(|| {
                format!("missing `\"value\"` field for tuple variant `{shown}::{variant}`")
            })?;
            let items = match raw_val.view() {
                View::Array(arr) => {
                    if arr.len() != tys.len() {
                        return Err(format!(
                            "variant `{shown}::{variant}` expected {} payload items, got {}",
                            tys.len(),
                            arr.len()
                        )
                        .into());
                    }
                    let mut out = Vec::with_capacity(tys.len());
                    for (index, (item, ty)) in arr.iter().zip(tys.iter()).enumerate() {
                        out.push(decode_value(item, ty, program, defaults).map_err(|e| {
                            e.at(Step::Index(index)).at(Step::Field("value".into()))
                        })?);
                    }
                    out
                }
                _ if tys.len() == 1 => {
                    vec![
                        decode_value(raw_val, &tys[0], program, defaults)
                            .map_err(|e| e.at(Step::Field("value".into())))?,
                    ]
                }
                _ => {
                    return Err(format!(
                        "expected array payload for `{shown}::{variant}`, got {}",
                        raw_val.shown()
                    )
                    .into());
                }
            };
            EnumData::Tuple(items)
        }
        VariantInfo::Struct(field_infos) => {
            let mut fs = Vec::with_capacity(field_infos.len());
            for fi in field_infos {
                let fv = if let Some(json_v) = val.get(&fi.name) {
                    decode_value(json_v, &fi.ty, program, defaults)
                        .map_err(|e| e.at(Step::Field(fi.name.clone())))?
                } else if let Some(absent) = absent_field(
                    &fi.ty,
                    (name.to_string(), format!("{variant}.{}", fi.name)),
                    program,
                    defaults,
                ) {
                    absent
                } else {
                    return Err(DecodeError::missing(&fi.name));
                };
                fs.push((fi.name.clone(), fv));
            }
            EnumData::Struct(fs)
        }
    };

    Ok(Value::Enum(Arc::new(EnumVal {
        enum_name: name.to_string(),
        variant: variant.to_string(),
        data,
    })))
}

/// An RFC 3339 time with `Z` or an offset (`+02:00`, converted to UTC), a
/// time without a zone (read as UTC) or a date `YYYY-MM-DD`, as nanoseconds
/// since 1970.
pub fn parse_iso_instant(raw: &str) -> Option<i128> {
    let trimmed = raw.trim();
    if let Some(zoned) = rsc_vm::time::parse_iso(trimmed) {
        return Some(zoned);
    }
    let day = rsc_vm::time::NANOS_PER_SECOND * 86_400;
    if let Some((date_s, time_s)) = trimmed.split_once('T') {
        let (year, month, day_of_month) = parse_ymd(date_s)?;
        let mut tp = time_s.split(':');
        let hour: i64 = tp.next()?.parse().ok()?;
        let min: i64 = tp.next()?.parse().ok()?;
        let written = tp.next()?;
        let (sec_str, fraction) = written.split_once('.').unwrap_or((written, ""));
        let sec: i64 = sec_str.parse().ok()?;
        let nanos = rsc_vm::time::parse_fraction(fraction)?;
        return Some(
            i128::from(days_from_civil(year, month, day_of_month)) * day
                + i128::from(hour * 3600 + min * 60 + sec) * rsc_vm::time::NANOS_PER_SECOND
                + i128::from(nanos),
        );
    }
    if let Some((year, month, day_of_month)) = parse_ymd(trimmed) {
        return Some(i128::from(days_from_civil(year, month, day_of_month)) * day);
    }
    None
}

/// Seconds since 1970 as a `DateTime`.
pub fn instant_of_unix(seconds: i64) -> Value {
    Value::DateTime(i128::from(seconds) * rsc_vm::time::NANOS_PER_SECOND)
}

fn parse_ymd(date_s: &str) -> Option<(i64, i64, i64)> {
    let mut dp = date_s.split('-');
    let year: i64 = dp.next()?.parse().ok()?;
    let month: i64 = dp.next()?.parse().ok()?;
    let day: i64 = dp.next()?.parse().ok()?;
    if dp.next().is_some() {
        return None;
    }
    Some((year, month, day))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use rsc_ir::IrEnumDef;
    use rsc_leaf_sdk::wire;

    use super::*;

    fn enum_def(name: &str, variants: &[(&str, VariantInfo)]) -> IrEnumDef {
        IrEnumDef {
            name: name.to_string(),
            variants: variants
                .iter()
                .map(|(variant, info)| (variant.to_string(), info.clone()))
                .collect(),
            variant_order: variants.iter().map(|(v, _)| v.to_string()).collect(),
            default_fns: HashMap::new(),
        }
    }

    fn enums() -> HashMap<String, IrEnumDef> {
        [
            enum_def(
                "Level",
                &[("Low", VariantInfo::Unit), ("High", VariantInfo::Unit)],
            ),
            enum_def(
                "Shape",
                &[
                    ("Empty", VariantInfo::Unit),
                    ("Mixed", VariantInfo::Tuple(vec![Ty::Int, Ty::String])),
                ],
            ),
            enum_def(
                JSON_PATCH,
                &[
                    (JSON_PATCH_ABSENT, VariantInfo::Unit),
                    (JSON_PATCH_NULL, VariantInfo::Unit),
                    (JSON_PATCH_SET, VariantInfo::Tuple(vec![Ty::Int])),
                ],
            ),
        ]
        .into_iter()
        .map(|def| (def.name.clone(), def))
        .collect()
    }

    fn enum_value(enum_name: &str, variant: &str, data: EnumData) -> Value {
        Value::Enum(Arc::new(EnumVal {
            enum_name: enum_name.to_string(),
            variant: variant.to_string(),
            data,
        }))
    }

    fn text(s: &str) -> Value {
        Value::String(Arc::new(s.to_string()))
    }

    fn corpus() -> Vec<Value> {
        let map = rsc_vm::map_keeping_first([
            (Value::Int(2), text("two")),
            (Value::Int(-1), text("minus")),
        ]);
        vec![
            Value::Unit,
            Value::Bool(true),
            Value::Int(i64::MIN),
            Value::Float(1.0),
            Value::Float(-0.0),
            Value::Float(1.5),
            Value::Float(1e300),
            Value::Decimal(Decimal::parse("12.50").unwrap()),
            Value::BigInt(Arc::new(
                parse_big_int("123456789012345678901234567890").unwrap(),
            )),
            text("grüße \"quoted\" \n 🦀"),
            Value::Bytes(Arc::new(vec![0, 1, 255])),
            Value::Bytes(Arc::new(Vec::new())),
            Value::DateTime(1_700_000_000_123_456_789),
            Value::Date(19_000),
            Value::Duration(5_400_000_000_000),
            Value::Zone(rsc_vm::time::zone_named("Europe/Berlin").unwrap()),
            Value::Tuple(Arc::new(vec![Value::Int(1), text("a")])),
            Value::List(Arc::new(Vec::new())),
            Value::Map(Arc::new(map)),
            Value::Option(Some(Box::new(Value::Option(None)))),
            Value::Option(Some(Box::new(Value::Int(3)))),
            Value::Struct(Arc::new(StructVal {
                name: "Row".to_string(),
                fields: vec![
                    ("id".to_string(), Value::Int(1)),
                    (
                        "gone".to_string(),
                        enum_value(JSON_PATCH, JSON_PATCH_ABSENT, EnumData::Unit),
                    ),
                    (
                        "set".to_string(),
                        enum_value(
                            JSON_PATCH,
                            JSON_PATCH_SET,
                            EnumData::Tuple(vec![Value::Int(4)]),
                        ),
                    ),
                    (
                        "cleared".to_string(),
                        enum_value(JSON_PATCH, JSON_PATCH_NULL, EnumData::Unit),
                    ),
                ],
            })),
            enum_value("Level", "High", EnumData::Unit),
            enum_value("Shape", "Empty", EnumData::Unit),
            enum_value(
                "Shape",
                "Mixed",
                EnumData::Tuple(vec![Value::Int(2), text("x")]),
            ),
            enum_value(
                "Shape",
                "Run",
                EnumData::Struct(vec![
                    ("byte".to_string(), Value::Int(97)),
                    (
                        "skipped".to_string(),
                        enum_value(JSON_PATCH, JSON_PATCH_ABSENT, EnumData::Unit),
                    ),
                ]),
            ),
            json_to_dynamic_value(&serde_json::json!({ "a": [1, 2.5, null, "s"] })),
            Value::Result {
                is_ok: false,
                val: Box::new(text("boom")),
            },
        ]
    }

    fn over_the_wire(value: &Value) -> LeafValue {
        let mut writer = wire::Writer::new();
        value.write_wire(&mut writer, &enums()).unwrap();
        wire::decode(&writer.into_bytes()).unwrap()
    }

    #[test]
    fn json_handler_sees_over_the_wire_the_json_it_saw_before() {
        for value in corpus() {
            let json: serde_json::Value =
                serde_json::from_str(&value.to_json(&enums()).unwrap()).unwrap();

            assert_eq!(over_the_wire(&value).to_json(), json, "{value:?}");
        }
    }

    #[test]
    fn bytes_cross_the_wire_as_one_raw_block() {
        assert_eq!(
            over_the_wire(&Value::Bytes(Arc::new(vec![7; 1000]))),
            LeafValue::Bytes(vec![7; 1000])
        );
    }

    #[test]
    fn float_that_is_not_a_number_crosses_the_wire() {
        assert!(matches!(
            over_the_wire(&Value::Float(f64::NAN)),
            LeafValue::Float(n) if n.is_nan()
        ));
    }

    #[test]
    fn dynamic_json_of_raw_bytes_is_an_array_of_numbers() {
        assert_eq!(
            dynamic_value(&LeafValue::Bytes(vec![1, 2])),
            json_to_dynamic_value(&serde_json::json!([1, 2]))
        );
    }

    #[test]
    fn scalar_from_the_wire_decodes_as_from_json() {
        let cases: Vec<(LeafValue, serde_json::Value, Ty)> = vec![
            (
                LeafValue::Bytes(vec![1, 2]),
                serde_json::json!([1, 2]),
                Ty::Bytes,
            ),
            (LeafValue::Float(1.0), serde_json::json!(1.0), Ty::Decimal),
            (
                LeafValue::UInt(u64::MAX),
                serde_json::json!(u64::MAX),
                Ty::BigInt,
            ),
            (LeafValue::Int(7), serde_json::json!(7), Ty::Float),
            (
                LeafValue::from("2026-12-12"),
                serde_json::json!("2026-12-12"),
                Ty::Date,
            ),
        ];
        for (leaf, json, ty) in cases {
            assert_eq!(
                decode_scalar(&leaf, &ty),
                decode_scalar(&json, &ty),
                "{ty:?}"
            );
        }
    }

    #[test]
    fn wrong_scalar_from_the_wire_names_the_value_as_json_does() {
        assert_eq!(
            decode_scalar(&LeafValue::from("x"), &Ty::Int),
            decode_scalar(&serde_json::json!("x"), &Ty::Int)
        );
    }
}
