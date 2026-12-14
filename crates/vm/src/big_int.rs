//! `BigInt`, a whole number of any size: how it is read from text and the
//! methods `std/math` gives it. Its operators are in `eval_binary`.

use std::sync::Arc;

use num_bigint::BigInt;
use num_traits::{Signed, ToPrimitive};

use crate::{Value, text};

/// The most bits a result of `pow` may have: far beyond any number a program
/// writes down, and small enough that a slip in the exponent stops the
/// program instead of taking all the memory.
const MAX_POW_BITS: u64 = 1 << 26;

const METHODS: &[&str] = &["pow", "to_base", "to_int"];

pub(crate) fn is_method(method: &str) -> bool {
    METHODS.contains(&method)
}

/// What `BigInt.parse(text, base)` accepts: an optional `-` and one or more
/// digits of the base, letters in either case, as `Int.parse` does.
pub(crate) fn parse(text: &str, base: u32) -> Option<BigInt> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(base)) {
        return None;
    }
    BigInt::parse_bytes(text.as_bytes(), base)
}

pub(crate) fn method(n: &BigInt, method: &str, args: &[Value]) -> Result<Value, String> {
    let int_argument = || match args.first() {
        Some(Value::Int(value)) => Ok(*value),
        _ => Err(format!("`{method}` expects an `Int`")),
    };
    Ok(match method {
        "to_int" => Value::Option(n.to_i64().map(|value| Box::new(Value::Int(value)))),
        "to_base" => {
            let base = text::checked_base(int_argument()?, "to_base")?;
            Value::String(Arc::new(n.to_str_radix(base)))
        }
        "pow" => Value::BigInt(Arc::new(pow(n, int_argument()?)?)),
        _ => return Err(format!("no method `{method}` on `BigInt`")),
    })
}

fn pow(n: &BigInt, exponent: i64) -> Result<BigInt, String> {
    let exponent = u32::try_from(exponent).map_err(|_| {
        format!(
            "`pow` needs an exponent from 0 to {}, found {exponent}",
            u32::MAX
        )
    })?;
    let magnitude_bits = n.abs().bits();
    if magnitude_bits > 1 && (magnitude_bits - 1).saturating_mul(u64::from(exponent)) > MAX_POW_BITS
    {
        return Err(format!(
            "BigInt overflow in `pow`: the result would have more than {MAX_POW_BITS} bits"
        ));
    }
    Ok(n.pow(exponent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_one_form_only() {
        assert_eq!(parse("-ff", 16), Some(BigInt::from(-255)));
        for refused in ["", "-", "+5", "1_000", " 7", "7 ", "12a"] {
            assert_eq!(parse(refused, 10), None, "{refused:?}");
        }
    }

    #[test]
    fn pow_refuses_a_result_beyond_the_limit() {
        assert!(pow(&BigInt::from(2), 1 << 27).is_err());
        assert_eq!(pow(&BigInt::from(1), 1 << 30), Ok(BigInt::from(1)));
    }
}
