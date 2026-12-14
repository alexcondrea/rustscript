//! Numbers as fixed-width bytes, big- or little-endian, and as varints
//! (the base-128 form of Protocol Buffers; signed ones zigzag-encoded).

use std::sync::Arc;

use crate::Value;

/// The longest varint, for a 64-bit number.
const MAX_VARINT_BYTES: usize = 10;

pub(crate) fn checked_size(size: i64, call: &str) -> Result<usize, String> {
    match size {
        1 | 2 | 4 | 8 => Ok(size as usize),
        _ => Err(format!(
            "`{call}` takes a size of 1, 2, 4 or 8 bytes, found {size}"
        )),
    }
}

/// `Bytes.from_int(n, size, little_endian)`: `n` in `size` bytes, as a
/// signed or an unsigned number of that width holds it.
pub(crate) fn from_int(n: i64, size: i64, little_endian: bool) -> Result<Vec<u8>, String> {
    let size = checked_size(size, "Bytes.from_int")?;
    let bits = size as u32 * 8;
    let fits = bits == 64 || (n >= -(1i64 << (bits - 1)) && n < (1i64 << bits));
    if !fits {
        return Err(format!(
            "{n} does not fit in {size} bytes; such a number is from {} to {}",
            -(1i64 << (bits - 1)),
            (1i64 << bits) - 1
        ));
    }
    let all = n.to_be_bytes();
    let mut bytes = all[8 - size..].to_vec();
    if little_endian {
        bytes.reverse();
    }
    Ok(bytes)
}

/// `data.read_int(offset, size, little_endian)` and `read_uint`: `None`
/// when the bytes are not there, or when an unsigned 8-byte number is
/// larger than the largest `Int`.
pub(crate) fn read(
    data: &[u8],
    method: &str,
    offset: i64,
    size: i64,
    little_endian: bool,
) -> Result<Option<i64>, String> {
    let size = checked_size(size, method)?;
    let Some(slice) = usize::try_from(offset)
        .ok()
        .and_then(|start| data.get(start..start.checked_add(size)?))
    else {
        return Ok(None);
    };
    let mut bytes = slice.to_vec();
    if little_endian {
        bytes.reverse();
    }
    let unsigned = bytes
        .iter()
        .fold(0u64, |value, &byte| (value << 8) | u64::from(byte));
    let bits = size as u32 * 8;
    Ok(if method == "read_int" {
        let shift = 64 - bits;
        Some(((unsigned << shift) as i64) >> shift)
    } else {
        i64::try_from(unsigned).ok()
    })
}

pub(crate) fn from_uvarint(n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = n;
    while rest >= 0x80 {
        out.push((rest as u8) | 0x80);
        rest >>= 7;
    }
    out.push(rest as u8);
    out
}

pub(crate) fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

/// The number at `offset` and how many bytes it took; `None` when the
/// varint is cut off, longer than 10 bytes or larger than 64 bits.
pub(crate) fn read_uvarint(data: &[u8], offset: i64) -> Option<(u64, usize)> {
    let start = usize::try_from(offset).ok()?;
    let mut value: u64 = 0;
    for (index, &byte) in data.get(start..)?.iter().enumerate().take(MAX_VARINT_BYTES) {
        let part = u64::from(byte & 0x7f);
        if index == MAX_VARINT_BYTES - 1 && byte > 1 {
            return None;
        }
        value |= part << (7 * index);
        if byte < 0x80 {
            return Some((value, index + 1));
        }
    }
    None
}

/// `data.read_varint(offset)` and `read_uvarint` as a `(Int, Int)?`.
pub(crate) fn read_varint_value(data: &[u8], method: &str, offset: i64) -> Value {
    let read = read_uvarint(data, offset).and_then(|(raw, length)| {
        let value = if method == "read_varint" {
            Some(((raw >> 1) as i64) ^ -((raw & 1) as i64))
        } else {
            i64::try_from(raw).ok()
        }?;
        Some((value, length))
    });
    Value::Option(read.map(|(value, length)| {
        Box::new(Value::Tuple(Arc::new(vec![
            Value::Int(value),
            Value::Int(length as i64),
        ])))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_width_numbers_round_trip_in_both_byte_orders() {
        let big = from_int(-2, 2, false).unwrap();
        let little = from_int(0x0102_0304, 4, true).unwrap();

        assert_eq!(
            (
                big.clone(),
                read(&big, "read_int", 0, 2, false).unwrap(),
                read(&big, "read_uint", 0, 2, false).unwrap(),
                little.clone(),
                read(&little, "read_uint", 0, 4, true).unwrap()
            ),
            (
                vec![0xff, 0xfe],
                Some(-2),
                Some(65534),
                vec![4, 3, 2, 1],
                Some(0x0102_0304)
            )
        );
    }

    #[test]
    fn varints_round_trip_at_their_limits() {
        for n in [0i64, 1, -1, 63, -64, 300, i64::MAX, i64::MIN] {
            let bytes = from_uvarint(zigzag(n));
            let Value::Option(Some(read)) = read_varint_value(&bytes, "read_varint", 0) else {
                panic!("{n} was not read back");
            };
            assert_eq!(
                *read,
                Value::Tuple(Arc::new(vec![
                    Value::Int(n),
                    Value::Int(bytes.len() as i64)
                ]))
            );
        }
        assert_eq!(from_uvarint(300), vec![0xac, 0x02]);
    }
}
