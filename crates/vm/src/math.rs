//! The methods `std/math` gives a `Float`. Each follows IEEE 754: a value
//! outside a function's domain is `NaN` (`(-1.0).sqrt()`), one too large is
//! an infinity, and neither stops the program.

use crate::Value;

const FLOAT_METHODS: &[&str] = &[
    "acos",
    "acosh",
    "asin",
    "asinh",
    "atan",
    "atan2",
    "atanh",
    "cbrt",
    "cos",
    "cosh",
    "exp",
    "exp_m1",
    "hypot",
    "is_finite",
    "is_infinite",
    "is_nan",
    "log",
    "log_1p",
    "pow",
    "sin",
    "sinh",
    "sqrt",
    "tan",
    "tanh",
    "to_bits",
];

pub(crate) fn is_float_method(method: &str) -> bool {
    FLOAT_METHODS.contains(&method)
}

pub(crate) fn float_method(x: f64, method: &str, args: &[Value]) -> Result<Value, String> {
    let other = || match args.first() {
        Some(Value::Float(other)) => Ok(*other),
        _ => Err(format!("`{method}` expects a `Float`")),
    };
    let float = Value::Float;
    Ok(match method {
        "acos" => float(x.acos()),
        "acosh" => float(x.acosh()),
        "asin" => float(x.asin()),
        "asinh" => float(x.asinh()),
        "atan" => float(x.atan()),
        "atan2" => float(x.atan2(other()?)),
        "atanh" => float(x.atanh()),
        "cbrt" => float(x.cbrt()),
        "cos" => float(x.cos()),
        "cosh" => float(x.cosh()),
        "exp" => float(x.exp()),
        "exp_m1" => float(x.exp_m1()),
        "hypot" => float(x.hypot(other()?)),
        "is_finite" => Value::Bool(x.is_finite()),
        "is_infinite" => Value::Bool(x.is_infinite()),
        "is_nan" => Value::Bool(x.is_nan()),
        "log" => float(log(x, other()?)),
        "log_1p" => float(x.ln_1p()),
        "pow" => float(x.powf(other()?)),
        "sin" => float(x.sin()),
        "sinh" => float(x.sinh()),
        "sqrt" => float(x.sqrt()),
        "tan" => float(x.tan()),
        "tanh" => float(x.tanh()),
        "to_bits" => Value::Int(i64::from_ne_bytes(x.to_bits().to_ne_bytes())),
        _ => return Err(format!("unknown method `Float.{method}`")),
    })
}

/// The logarithm of `x` to `base`, exact for the powers of 2 and 10 in those
/// bases: `1000.0.log(10.0)` is `3.0`, not `2.9999999999999996`.
fn log(x: f64, base: f64) -> f64 {
    if base == 2.0 {
        x.log2()
    } else if base == 10.0 {
        x.log10()
    } else if base == std::f64::consts::E {
        x.ln()
    } else {
        x.ln() / base.ln()
    }
}
