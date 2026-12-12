//! Typed JSON decoder (`json::decode<T>`) & dynamic JSON parser (`json::parse`).

use std::sync::Arc;

use rsc_diagnostics::{
    JSON_PATCH, JSON_PATCH_ABSENT, JSON_PATCH_NULL, JSON_PATCH_SET, display_name, is_json_patch,
};
use rsc_ir::{Decimal, Ty};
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
    let (variant, data) = match val {
        serde_json::Value::Null => ("Null", EnumData::Unit),
        serde_json::Value::Bool(b) => ("Bool", EnumData::Tuple(vec![Value::Bool(*b)])),
        serde_json::Value::Number(n) => {
            let number = match n.as_i64() {
                Some(whole) => Value::Int(whole),
                None => Value::Float(n.as_f64().unwrap_or(0.0)),
            };
            ("Number", EnumData::Tuple(vec![number]))
        }
        serde_json::Value::String(s) => (
            "Str",
            EnumData::Tuple(vec![Value::String(Arc::new(s.clone()))]),
        ),
        serde_json::Value::Array(arr) => {
            let items = arr.iter().map(json_to_dynamic_value).collect();
            ("Arr", EnumData::Tuple(vec![Value::List(Arc::new(items))]))
        }
        serde_json::Value::Object(map) => {
            let entries = map
                .iter()
                .map(|(k, v)| (Value::String(Arc::new(k.clone())), json_to_dynamic_value(v)))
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

fn decode_value(
    val: &serde_json::Value,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    if let Some(inner) = patch_inner(ty, program) {
        let patch = match val {
            serde_json::Value::Null => patch_value(JSON_PATCH_NULL, EnumData::Unit),
            other => patch_value(
                JSON_PATCH_SET,
                EnumData::Tuple(vec![decode_value(other, inner, program, defaults)?]),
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

fn decode_scalar(val: &serde_json::Value, ty: &Ty) -> Result<Value, String> {
    match ty {
        Ty::Unit => match val {
            serde_json::Value::Null => Ok(Value::Unit),
            other => Err(format!("expected null for `()`, got {other}")),
        },
        Ty::Bool => match val {
            serde_json::Value::Bool(b) => Ok(Value::Bool(*b)),
            other => Err(format!("expected Bool, got {other}")),
        },
        Ty::Int => match val {
            serde_json::Value::Number(n) => n
                .as_i64()
                .map(Value::Int)
                .ok_or_else(|| format!("expected Int, got {n}")),
            other => Err(format!("expected Int, got {other}")),
        },
        Ty::Float => match val {
            serde_json::Value::Number(n) => n
                .as_f64()
                .map(Value::Float)
                .ok_or_else(|| format!("expected Float, got {n}")),
            other => Err(format!("expected Float, got {other}")),
        },
        Ty::Decimal => match val {
            serde_json::Value::String(s) => Decimal::parse(s)
                .map(Value::Decimal)
                .ok_or_else(|| format!("invalid Decimal string `{s}`")),
            serde_json::Value::Number(n) => Decimal::parse(&n.to_string())
                .map(Value::Decimal)
                .ok_or_else(|| format!("invalid Decimal number `{n}`")),
            other => Err(format!("expected Decimal string or number, got {other}")),
        },
        Ty::BigInt => match val {
            serde_json::Value::String(s) => parse_big_int(s)
                .map(|n| Value::BigInt(Arc::new(n)))
                .ok_or_else(|| format!("invalid BigInt string `{s}`")),
            serde_json::Value::Number(n) => n
                .as_i64()
                .map(BigInt::from)
                .or_else(|| n.as_u64().map(BigInt::from))
                .map(|n| Value::BigInt(Arc::new(n)))
                .ok_or_else(|| {
                    format!("expected a whole number for BigInt, got {n}; a number beyond 64 bits is written as a JSON string")
                }),
            other => Err(format!("expected BigInt string or number, got {other}")),
        },
        Ty::String => match val {
            serde_json::Value::String(s) => Ok(Value::String(Arc::new(s.clone()))),
            other => Err(format!("expected String, got {other}")),
        },
        Ty::Bytes => match val {
            serde_json::Value::Array(arr) => {
                let mut bytes = Vec::with_capacity(arr.len());
                for item in arr {
                    let b = item
                        .as_u64()
                        .and_then(|n| u8::try_from(n).ok())
                        .ok_or_else(|| format!("expected byte 0..=255, got {item}"))?;
                    bytes.push(b);
                }
                Ok(Value::Bytes(Arc::new(bytes)))
            }
            serde_json::Value::String(s) => Ok(Value::Bytes(Arc::new(s.as_bytes().to_vec()))),
            other => Err(format!("expected Bytes array or string, got {other}")),
        },
        Ty::DateTime => match val {
            serde_json::Value::String(s) => parse_iso_instant(s)
                .map(Value::DateTime)
                .ok_or_else(|| format!("invalid ISO-8601 DateTime string `{s}`")),
            serde_json::Value::Number(n) => n
                .as_i64()
                .map(instant_of_unix)
                .ok_or_else(|| format!("invalid unix timestamp `{n}`")),
            other => Err(format!(
                "expected DateTime ISO string or unix int, got {other}"
            )),
        },
        Ty::Duration => match val {
            serde_json::Value::String(s) => rsc_vm::time::parse_duration(s)
                .map(Value::Duration)
                .ok_or_else(|| {
                    format!("invalid Duration `{s}`, expected such as `1h30m` or `250ms`")
                }),
            other => Err(format!(
                "expected Duration string such as `1h30m`, got {other}"
            )),
        },
        Ty::Date => match val {
            serde_json::Value::String(s) => parse_ymd(s)
                .and_then(|(year, month, day)| rsc_vm::time::date_from_parts(year, month, day))
                .map(Value::Date)
                .ok_or_else(|| format!("invalid Date `{s}`, expected `YYYY-MM-DD`")),
            other => Err(format!("expected Date string `YYYY-MM-DD`, got {other}")),
        },
        Ty::Zone => match val {
            serde_json::Value::String(s) => {
                rsc_vm::time::zone_named(s).map(Value::Zone).ok_or_else(|| {
                    format!("unknown time zone `{s}`, expected such as `Europe/Berlin`")
                })
            }
            other => Err(format!(
                "expected time zone name such as `Europe/Berlin`, got {other}"
            )),
        },
        Ty::Json | Ty::Dynamic => Ok(json_to_dynamic_value(val)),
        other => Err(format!(
            "cannot decode JSON into unsupported type `{}`",
            other.display()
        )),
    }
}

fn decode_container(
    val: &serde_json::Value,
    ty: &Ty,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    match ty {
        Ty::Option(inner) => match val {
            serde_json::Value::Null => Ok(Value::Option(None)),
            other => Ok(Value::Option(Some(Box::new(decode_value(
                other, inner, program, defaults,
            )?)))),
        },
        Ty::List(inner) => match val {
            serde_json::Value::Array(arr) => {
                let mut out = Vec::with_capacity(arr.len());
                for (index, item) in arr.iter().enumerate() {
                    out.push(
                        decode_value(item, inner, program, defaults)
                            .map_err(|e| e.at(Step::Index(index)))?,
                    );
                }
                Ok(Value::List(Arc::new(out)))
            }
            other => Err(format!("expected JSON array for List, got {other}").into()),
        },
        Ty::Tuple(elems) => match val {
            serde_json::Value::Array(arr) if arr.len() == elems.len() => {
                let mut out = Vec::with_capacity(elems.len());
                for (index, (item, elem_ty)) in arr.iter().zip(elems.iter()).enumerate() {
                    out.push(
                        decode_value(item, elem_ty, program, defaults)
                            .map_err(|e| e.at(Step::Index(index)))?,
                    );
                }
                Ok(Value::Tuple(Arc::new(out)))
            }
            serde_json::Value::Array(arr) => Err(format!(
                "expected tuple of length {}, got array of length {}",
                elems.len(),
                arr.len()
            )
            .into()),
            other => Err(format!("expected JSON array for tuple, got {other}").into()),
        },
        Ty::Map(k_ty, v_ty) => match val {
            serde_json::Value::Object(obj) => {
                let mut entries = Vec::with_capacity(obj.len());
                for (k, v) in obj {
                    let key_val = parse_map_key(k, k_ty)?;
                    let val_rsc = decode_value(v, v_ty, program, defaults)
                        .map_err(|e| e.at(Step::Key(k.clone())))?;
                    entries.push((key_val, val_rsc));
                }
                Ok(Value::Map(Arc::new(rsc_vm::map_keeping_first(entries))))
            }
            other => Err(format!("expected JSON object for Map, got {other}").into()),
        },
        Ty::Result(ok_ty, err_ty) => match val {
            serde_json::Value::Object(obj) => {
                let tag = obj
                    .get("type")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "expected `type` tag on Result JSON".to_string())?;
                let inner_val = obj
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
            other => Err(format!("expected JSON object for Result, got {other}").into()),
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

fn decode_struct(
    val: &serde_json::Value,
    name: &str,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    let shown = display_name(name);
    let Some(struct_def) = program.structs.get(name) else {
        return Err(format!("unknown struct `{shown}`").into());
    };
    let serde_json::Value::Object(obj) = val else {
        return Err(format!("expected JSON object for struct `{shown}`, got {val}").into());
    };

    let mut fields = Vec::with_capacity(struct_def.fields.len());
    for f in &struct_def.fields {
        let fv = if let Some(json_v) = obj.get(&f.name) {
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

fn decode_enum(
    val: &serde_json::Value,
    name: &str,
    program: &CompiledProgram,
    defaults: &FieldDefaults,
) -> Result<Value, DecodeError> {
    if let Some(def) = crate::unit_enum(name, program) {
        let shown = match val {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        return Ok(crate::unit_enum_from_text(def, val.as_str(), &shown, None)?);
    }
    let shown = display_name(name);
    let Some(enum_def) = program.enums.get(name) else {
        return Err(format!("unknown enum `{shown}`").into());
    };
    let serde_json::Value::Object(obj) = val else {
        return Err(format!(
            "expected JSON object with `\"type\"` tag for enum `{shown}`, got {val}"
        )
        .into());
    };
    let variant = obj
        .get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("missing `\"type\"` discriminator for enum `{shown}`"))?;

    let Some(v_info) = enum_def.variants.get(variant) else {
        return Err(format!("enum `{shown}` has no variant `{variant}`").into());
    };

    let data = match v_info {
        VariantInfo::Unit => EnumData::Unit,
        VariantInfo::Tuple(tys) => {
            let raw_val = obj.get("value").ok_or_else(|| {
                format!("missing `\"value\"` field for tuple variant `{shown}::{variant}`")
            })?;
            let items = match raw_val {
                serde_json::Value::Array(arr) => {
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
                single if tys.len() == 1 => {
                    vec![
                        decode_value(single, &tys[0], program, defaults)
                            .map_err(|e| e.at(Step::Field("value".into())))?,
                    ]
                }
                other => {
                    return Err(format!(
                        "expected array payload for `{shown}::{variant}`, got {other}"
                    )
                    .into());
                }
            };
            EnumData::Tuple(items)
        }
        VariantInfo::Struct(field_infos) => {
            let mut fs = Vec::with_capacity(field_infos.len());
            for fi in field_infos {
                let fv = if let Some(json_v) = obj.get(&fi.name) {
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
