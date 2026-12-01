//! Typed JSON decoder (`json::decode<T>`) & dynamic JSON parser (`json::parse`).

use std::sync::Arc;

use rsc_diagnostics::display_name;
use rsc_ir::{Decimal, IrExpr, IrUnaryOp, Ty};
use rsc_parser::ast::Expr as AstExpr;
use rsc_typeck::VariantInfo;
use rsc_vm::{CapabilityCallCtx, CompiledProgram, EnumData, EnumVal, StructVal, Value};

/// Handles `json::decode<T>` and `json::parse` VM builtin extension calls.
pub fn handle_json_builtin(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match (ctx.cap, ctx.method) {
        ("Json", "decode") => {
            let Some(Value::String(raw)) = args.first() else {
                return Err("json::decode expects a String argument".into());
            };
            let parsed: serde_json::Value = match serde_json::from_str(raw) {
                Ok(v) => v,
                Err(e) => return Ok(err_string(format!("invalid JSON: {e}"))),
            };
            let Some(target_ty) = ctx.type_arg else {
                return Ok(ok_val(json_to_dynamic_value(&parsed)));
            };
            match json_value_to_rsc(&parsed, target_ty, ctx.program) {
                Ok(v) => Ok(ok_val(v)),
                Err(e) => Ok(err_string(e)),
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
    Value::Result {
        is_ok: false,
        val: Box::new(Value::String(Arc::new(msg))),
    }
}

/// Converts any `serde_json::Value` into the dynamic `Json` enum value
/// (`Json::Null`, `Json::Bool`, `Json::Number`, `Json::Str`, `Json::Arr`, `Json::Obj`).
pub fn json_to_dynamic_value(val: &serde_json::Value) -> Value {
    let (variant, data) = match val {
        serde_json::Value::Null => ("Null", EnumData::Unit),
        serde_json::Value::Bool(b) => ("Bool", EnumData::Tuple(vec![Value::Bool(*b)])),
        serde_json::Value::Number(n) => (
            "Number",
            EnumData::Tuple(vec![Value::Float(n.as_f64().unwrap_or(0.0))]),
        ),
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
) -> Result<Value, String> {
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
            serde_json::Value::String(s) => parse_iso_unix(s)
                .map(Value::DateTime)
                .ok_or_else(|| format!("invalid ISO-8601 DateTime string `{s}`")),
            serde_json::Value::Number(n) => n
                .as_i64()
                .map(Value::DateTime)
                .ok_or_else(|| format!("invalid unix timestamp `{n}`")),
            other => Err(format!(
                "expected DateTime ISO string or unix int, got {other}"
            )),
        },
        Ty::Json | Ty::Dynamic => Ok(json_to_dynamic_value(val)),
        Ty::Option(inner) => match val {
            serde_json::Value::Null => Ok(Value::Option(None)),
            other => Ok(Value::Option(Some(Box::new(json_value_to_rsc(
                other, inner, program,
            )?)))),
        },
        Ty::List(inner) => match val {
            serde_json::Value::Array(arr) => {
                let mut out = Vec::with_capacity(arr.len());
                for item in arr {
                    out.push(json_value_to_rsc(item, inner, program)?);
                }
                Ok(Value::List(Arc::new(out)))
            }
            other => Err(format!("expected JSON array for List, got {other}")),
        },
        Ty::Tuple(elems) => match val {
            serde_json::Value::Array(arr) if arr.len() == elems.len() => {
                let mut out = Vec::with_capacity(elems.len());
                for (item, elem_ty) in arr.iter().zip(elems.iter()) {
                    out.push(json_value_to_rsc(item, elem_ty, program)?);
                }
                Ok(Value::Tuple(Arc::new(out)))
            }
            serde_json::Value::Array(arr) => Err(format!(
                "expected tuple of length {}, got array of length {}",
                elems.len(),
                arr.len()
            )),
            other => Err(format!("expected JSON array for tuple, got {other}")),
        },
        Ty::Map(k_ty, v_ty) => match val {
            serde_json::Value::Object(obj) => {
                let mut entries = Vec::with_capacity(obj.len());
                for (k, v) in obj {
                    let key_val = parse_map_key(k, k_ty)?;
                    let val_rsc = json_value_to_rsc(v, v_ty, program)?;
                    entries.push((key_val, val_rsc));
                }
                Ok(Value::Map(Arc::new(entries)))
            }
            other => Err(format!("expected JSON object for Map, got {other}")),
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
                        val: Box::new(json_value_to_rsc(inner_val, ok_ty, program)?),
                    }),
                    "Err" => Ok(Value::Result {
                        is_ok: false,
                        val: Box::new(json_value_to_rsc(inner_val, err_ty, program)?),
                    }),
                    other => Err(format!("invalid Result tag `{other}`")),
                }
            }
            other => Err(format!("expected JSON object for Result, got {other}")),
        },
        Ty::Struct { name, .. } => decode_struct(val, name, program),
        Ty::Enum { name, .. } => decode_enum(val, name, program),
        other => Err(format!(
            "cannot decode JSON into unsupported type `{}`",
            other.display()
        )),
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
) -> Result<Value, String> {
    let shown = display_name(name);
    let Some(struct_def) = program.structs.get(name) else {
        return Err(format!("unknown struct `{shown}`"));
    };
    let serde_json::Value::Object(obj) = val else {
        return Err(format!(
            "expected JSON object for struct `{shown}`, got {val}"
        ));
    };

    let mut fields = Vec::with_capacity(struct_def.fields.len());
    for f in &struct_def.fields {
        let fv = if let Some(json_v) = obj.get(&f.name) {
            json_value_to_rsc(json_v, &f.ty, program)?
        } else if matches!(f.ty, Ty::Option(_)) {
            Value::Option(None)
        } else if let Some(def_expr) = &f.default {
            eval_simple_ir_default(def_expr)
                .ok_or_else(|| format!("missing field `{}` on struct `{shown}`", f.name))?
        } else {
            return Err(format!(
                "missing required field `{}` on struct `{shown}`",
                f.name
            ));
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
) -> Result<Value, String> {
    let shown = display_name(name);
    let Some(enum_def) = program.enums.get(name) else {
        return Err(format!("unknown enum `{shown}`"));
    };
    let serde_json::Value::Object(obj) = val else {
        return Err(format!(
            "expected JSON object with `\"type\"` tag for enum `{shown}`, got {val}"
        ));
    };
    let variant = obj
        .get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("missing `\"type\"` discriminator for enum `{shown}`"))?;

    let Some(v_info) = enum_def.variants.get(variant) else {
        return Err(format!("enum `{shown}` has no variant `{variant}`"));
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
                        ));
                    }
                    let mut out = Vec::with_capacity(tys.len());
                    for (item, ty) in arr.iter().zip(tys.iter()) {
                        out.push(json_value_to_rsc(item, ty, program)?);
                    }
                    out
                }
                single if tys.len() == 1 => {
                    vec![json_value_to_rsc(single, &tys[0], program)?]
                }
                other => {
                    return Err(format!(
                        "expected array payload for `{shown}::{variant}`, got {other}"
                    ));
                }
            };
            EnumData::Tuple(items)
        }
        VariantInfo::Struct(field_infos) => {
            let mut fs = Vec::with_capacity(field_infos.len());
            for fi in field_infos {
                let fv = if let Some(json_v) = obj.get(&fi.name) {
                    json_value_to_rsc(json_v, &fi.ty, program)?
                } else if matches!(fi.ty, Ty::Option(_)) {
                    Value::Option(None)
                } else if let Some(def_ast) = &fi.default_expr {
                    eval_simple_ast_default(def_ast).ok_or_else(|| {
                        format!(
                            "missing field `{}` on variant `{shown}::{variant}`",
                            fi.name
                        )
                    })?
                } else {
                    return Err(format!(
                        "missing required field `{}` on variant `{shown}::{variant}`",
                        fi.name
                    ));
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

/// Evaluates simple literal defaults from lowered IR (`IrFieldDef.default`).
pub fn eval_simple_ir_default(expr: &IrExpr) -> Option<Value> {
    match expr {
        IrExpr::Unit => Some(Value::Unit),
        IrExpr::Bool(b) => Some(Value::Bool(*b)),
        IrExpr::Int(n) => Some(Value::Int(*n)),
        IrExpr::Float(f) => Some(Value::Float(*f)),
        IrExpr::Decimal(d) => Some(Value::Decimal(*d)),
        IrExpr::String(s) => Some(Value::String(Arc::new(s.clone()))),
        IrExpr::MakeOption(None) => Some(Value::Option(None)),
        IrExpr::MakeOption(Some(inner)) => Some(Value::Option(Some(Box::new(
            eval_simple_ir_default(inner)?,
        )))),
        IrExpr::MakeList(elems) => {
            let mut out = Vec::with_capacity(elems.len());
            for e in elems {
                out.push(eval_simple_ir_default(e)?);
            }
            Some(Value::List(Arc::new(out)))
        }
        IrExpr::MakeTuple(elems) => {
            let mut out = Vec::with_capacity(elems.len());
            for e in elems {
                out.push(eval_simple_ir_default(e)?);
            }
            Some(Value::Tuple(Arc::new(out)))
        }
        IrExpr::MakeMap(entries) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                out.push((eval_simple_ir_default(k)?, eval_simple_ir_default(v)?));
            }
            Some(Value::Map(Arc::new(out)))
        }
        IrExpr::MakeStruct { name, fields } => {
            let mut fs = Vec::with_capacity(fields.len());
            for (k, v) in fields {
                fs.push((k.clone(), eval_simple_ir_default(v)?));
            }
            Some(Value::Struct(Arc::new(StructVal {
                name: name.clone(),
                fields: fs,
            })))
        }
        IrExpr::Unary {
            op: IrUnaryOp::Neg,
            expr: inner,
        } => match eval_simple_ir_default(inner)? {
            Value::Int(n) => n.checked_neg().map(Value::Int),
            Value::Float(f) => Some(Value::Float(-f)),
            Value::Decimal(d) => d.checked_neg().map(Value::Decimal),
            _ => None,
        },
        _ => None,
    }
}

fn eval_simple_ast_default(expr: &AstExpr) -> Option<Value> {
    match expr {
        AstExpr::Unit(_) => Some(Value::Unit),
        AstExpr::Bool(b, _) => Some(Value::Bool(*b)),
        AstExpr::Int(n, _) => Some(Value::Int(*n)),
        AstExpr::Float(f, _) => Some(Value::Float(*f)),
        AstExpr::Decimal(raw, _) => Decimal::parse(raw).map(Value::Decimal),
        AstExpr::String(s, _) => Some(Value::String(Arc::new(s.clone()))),
        AstExpr::List(elems, _) => {
            let mut out = Vec::with_capacity(elems.len());
            for e in elems {
                out.push(eval_simple_ast_default(e)?);
            }
            Some(Value::List(Arc::new(out)))
        }
        AstExpr::Map(entries, _) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                out.push((eval_simple_ast_default(k)?, eval_simple_ast_default(v)?));
            }
            Some(Value::Map(Arc::new(out)))
        }
        _ => None,
    }
}

/// Minimal civil-calendar UTC ISO-8601 parser (`YYYY-MM-DDTHH:MM:SSZ` or `+00:00` or `YYYY-MM-DD`).
pub fn parse_iso_unix(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if let Some(date_only) = trimmed
        .strip_suffix('Z')
        .or_else(|| trimmed.strip_suffix("+00:00"))
    {
        let (date_s, time_s) = date_only.split_once('T')?;
        let (year, month, day) = parse_ymd(date_s)?;
        let mut tp = time_s.split(':');
        let hour: i64 = tp.next()?.parse().ok()?;
        let min: i64 = tp.next()?.parse().ok()?;
        let sec_str = tp.next()?.split('.').next()?;
        let sec: i64 = sec_str.parse().ok()?;
        return Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + min * 60 + sec);
    }
    if let Some((date_s, time_s)) = trimmed.split_once('T') {
        let (year, month, day) = parse_ymd(date_s)?;
        let mut tp = time_s.split(':');
        let hour: i64 = tp.next()?.parse().ok()?;
        let min: i64 = tp.next()?.parse().ok()?;
        let sec_str = tp.next()?.split('.').next()?;
        let sec: i64 = sec_str.parse().ok()?;
        return Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + min * 60 + sec);
    }
    if let Some((year, month, day)) = parse_ymd(trimmed) {
        return Some(days_from_civil(year, month, day) * 86_400);
    }
    None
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
