//! The binary wire format between `rsc` and a leaf library.
//!
//! A value is a tag byte followed by its body. Numbers are little-endian,
//! lengths and counts are unsigned LEB128 varints, and an `Int` is a zigzag
//! varint, so small numbers of either sign take one byte:
//!
//! | tag | value | body |
//! |-----|-------|------|
//! | 0 | `Null` | none |
//! | 1 | `false` | none |
//! | 2 | `true` | none |
//! | 3 | `Int` | zigzag varint |
//! | 4 | `UInt` | varint |
//! | 5 | `Float` | 8 bytes, IEEE 754 |
//! | 6 | `String` | varint length, UTF-8 |
//! | 7 | `Bytes` | varint length, the bytes |
//! | 8 | `List` | varint count, the values |
//! | 9 | `Object` | varint count, each key as varint length and UTF-8, then its value |
//!
//! The arguments of a call are one `List`. A reply is `0` and the value, or
//! `1`, a kind byte (`0` Internal, `1` Invalid, `2` NotFound, `3` Conflict)
//! and the message as varint length and UTF-8.

use std::borrow::Cow;

use crate::{ErrorKind, LeafError};

/// The version of the wire format that this SDK speaks. A library exports it
/// as `rsc_leaf_wire`.
pub const LEAF_WIRE: u32 = 1;

/// How deep values may nest in a message.
pub const MAX_DEPTH: usize = 256;

const NULL: u8 = 0;
const FALSE: u8 = 1;
const TRUE: u8 = 2;
const INT: u8 = 3;
const UINT: u8 = 4;
const FLOAT: u8 = 5;
const STRING: u8 = 6;
const BYTES: u8 = 7;
const LIST: u8 = 8;
const OBJECT: u8 = 9;

const REPLY_OK: u8 = 0;
const REPLY_ERR: u8 = 1;

/// A value as it crosses the boundary. It has the shape of the JSON that
/// `rsc` writes for a RustScript value, with raw `Bytes` beside it:
///
/// - `Unit` and `None` are `Null`, `Some(v)` is `v`;
/// - `Int` is `Int`, `Float` is `Float`;
/// - `String`, `Decimal`, `BigInt`, `DateTime`, `Date`, `Duration` and a
///   time zone are `String`, written as `json::encode` writes them;
/// - `Bytes` is `Bytes`;
/// - a list or a tuple is `List`, a `Map` is an `Object` with its keys as
///   text, a struct is an `Object` of its fields;
/// - an enum whose variants carry no data is the name of its variant as a
///   `String`; any other is an `Object` with the variant under `"type"`, the
///   payload of a tuple variant as a `List` under `"value"`, and the fields
///   of a struct variant beside `"type"`.
///
/// A reply is read into the return type of the contract the same way.
/// `UInt` holds a whole number above `Int`'s range, for a `BigInt`.
#[derive(Debug, Clone, PartialEq)]
pub enum LeafValue {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<LeafValue>),
    Object(Vec<(String, LeafValue)>),
}

impl LeafValue {
    /// An `Object` of these fields, in this order.
    pub fn object<K: Into<String>>(fields: impl IntoIterator<Item = (K, LeafValue)>) -> Self {
        LeafValue::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    pub fn is_null(&self) -> bool {
        matches!(self, LeafValue::Null)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            LeafValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            LeafValue::Int(n) => Some(*n),
            LeafValue::UInt(n) => i64::try_from(*n).ok(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            LeafValue::Float(n) => Some(*n),
            LeafValue::Int(n) => Some(*n as f64),
            LeafValue::UInt(n) => Some(*n as f64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            LeafValue::String(s) => Some(s),
            _ => None,
        }
    }

    /// The bytes of a `Bytes`, or of a `List` of whole numbers 0 to 255, as
    /// a library called through JSON receives `Bytes`.
    pub fn as_bytes(&self) -> Option<Cow<'_, [u8]>> {
        match self {
            LeafValue::Bytes(b) => Some(Cow::Borrowed(b)),
            LeafValue::List(items) => items
                .iter()
                .map(|item| item.as_i64().and_then(|n| u8::try_from(n).ok()))
                .collect::<Option<Vec<u8>>>()
                .map(Cow::Owned),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[LeafValue]> {
        match self {
            LeafValue::List(items) => Some(items),
            _ => None,
        }
    }

    /// The value of the first field `key` of an `Object`.
    pub fn get(&self, key: &str) -> Option<&LeafValue> {
        match self {
            LeafValue::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value as JSON: `Bytes` as an array of numbers, a `Float` that is
    /// not a number as `null`.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            LeafValue::Null => serde_json::Value::Null,
            LeafValue::Bool(b) => serde_json::Value::Bool(*b),
            LeafValue::Int(n) => serde_json::Value::from(*n),
            LeafValue::UInt(n) => serde_json::Value::from(*n),
            LeafValue::Float(n) => float_to_json(*n),
            LeafValue::String(s) => serde_json::Value::String(s.clone()),
            LeafValue::Bytes(b) => serde_json::Value::Array(
                b.iter()
                    .map(|&byte| serde_json::Value::from(byte))
                    .collect(),
            ),
            LeafValue::List(items) => {
                serde_json::Value::Array(items.iter().map(LeafValue::to_json).collect())
            }
            LeafValue::Object(fields) => serde_json::Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_json()))
                    .collect(),
            ),
        }
    }

    /// A JSON value as one of the wire. A JSON number is an `Int`, a `UInt`
    /// above `Int`'s range, or a `Float`.
    pub fn from_json(value: &serde_json::Value) -> Self {
        match value {
            serde_json::Value::Null => LeafValue::Null,
            serde_json::Value::Bool(b) => LeafValue::Bool(*b),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    LeafValue::Int(i)
                } else if let Some(u) = n.as_u64() {
                    LeafValue::UInt(u)
                } else {
                    LeafValue::Float(n.as_f64().unwrap_or(f64::NAN))
                }
            }
            serde_json::Value::String(s) => LeafValue::String(s.clone()),
            serde_json::Value::Array(items) => {
                LeafValue::List(items.iter().map(LeafValue::from_json).collect())
            }
            serde_json::Value::Object(fields) => LeafValue::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), LeafValue::from_json(v)))
                    .collect(),
            ),
        }
    }
}

/// A `Float` as JSON reads the text `rsc` writes for it: a whole number
/// without a fraction, as Rust writes `1.0` as `1`, is a JSON integer.
fn float_to_json(n: f64) -> serde_json::Value {
    if !n.is_finite() {
        return serde_json::Value::Null;
    }
    serde_json::from_str(&n.to_string()).unwrap_or(serde_json::Value::Null)
}

impl From<bool> for LeafValue {
    fn from(b: bool) -> Self {
        LeafValue::Bool(b)
    }
}

impl From<i64> for LeafValue {
    fn from(n: i64) -> Self {
        LeafValue::Int(n)
    }
}

impl From<f64> for LeafValue {
    fn from(n: f64) -> Self {
        LeafValue::Float(n)
    }
}

impl From<String> for LeafValue {
    fn from(s: String) -> Self {
        LeafValue::String(s)
    }
}

impl From<&str> for LeafValue {
    fn from(s: &str) -> Self {
        LeafValue::String(s.to_string())
    }
}

impl From<Vec<u8>> for LeafValue {
    fn from(b: Vec<u8>) -> Self {
        LeafValue::Bytes(b)
    }
}

impl From<Vec<LeafValue>> for LeafValue {
    fn from(items: Vec<LeafValue>) -> Self {
        LeafValue::List(items)
    }
}

impl<T: Into<LeafValue>> From<Option<T>> for LeafValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(LeafValue::Null, Into::into)
    }
}

/// Writes values in the wire format, one after another.
#[derive(Debug, Default)]
pub struct Writer {
    out: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    pub fn null(&mut self) {
        self.out.push(NULL);
    }

    pub fn bool(&mut self, b: bool) {
        self.out.push(if b { TRUE } else { FALSE });
    }

    pub fn int(&mut self, n: i64) {
        self.out.push(INT);
        self.varint(((n << 1) ^ (n >> 63)) as u64);
    }

    pub fn uint(&mut self, n: u64) {
        self.out.push(UINT);
        self.varint(n);
    }

    pub fn float(&mut self, n: f64) {
        self.out.push(FLOAT);
        self.out.extend_from_slice(&n.to_le_bytes());
    }

    pub fn string(&mut self, s: &str) {
        self.out.push(STRING);
        self.block(s.as_bytes());
    }

    pub fn bytes(&mut self, b: &[u8]) {
        self.out.push(BYTES);
        self.block(b);
    }

    /// The start of a list of `count` values, which follow.
    pub fn list(&mut self, count: usize) {
        self.out.push(LIST);
        self.varint(count as u64);
    }

    /// The start of an object of `count` fields, each a [`Writer::key`] and
    /// its value.
    pub fn object(&mut self, count: usize) {
        self.out.push(OBJECT);
        self.varint(count as u64);
    }

    pub fn key(&mut self, key: &str) {
        self.block(key.as_bytes());
    }

    pub fn value(&mut self, value: &LeafValue) {
        match value {
            LeafValue::Null => self.null(),
            LeafValue::Bool(b) => self.bool(*b),
            LeafValue::Int(n) => self.int(*n),
            LeafValue::UInt(n) => self.uint(*n),
            LeafValue::Float(n) => self.float(*n),
            LeafValue::String(s) => self.string(s),
            LeafValue::Bytes(b) => self.bytes(b),
            LeafValue::List(items) => {
                self.list(items.len());
                for item in items {
                    self.value(item);
                }
            }
            LeafValue::Object(fields) => {
                self.object(fields.len());
                for (k, v) in fields {
                    self.key(k);
                    self.value(v);
                }
            }
        }
    }

    fn block(&mut self, data: &[u8]) {
        self.varint(data.len() as u64);
        self.out.extend_from_slice(data);
    }

    fn varint(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.out.push((n as u8) | 0x80);
            n >>= 7;
        }
        self.out.push(n as u8);
    }
}

/// One value in the wire format.
pub fn encode(value: &LeafValue) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.value(value);
    writer.into_bytes()
}

/// The arguments of a call: one list.
pub fn encode_args(args: &[LeafValue]) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.list(args.len());
    for arg in args {
        writer.value(arg);
    }
    writer.into_bytes()
}

/// The reply of a call.
pub fn encode_reply(reply: &Result<LeafValue, LeafError>) -> Vec<u8> {
    let mut writer = Writer::new();
    match reply {
        Ok(value) => {
            writer.out.push(REPLY_OK);
            writer.value(value);
        }
        Err(error) => {
            writer.out.push(REPLY_ERR);
            writer.out.push(match error.kind {
                ErrorKind::Internal => 0,
                ErrorKind::Invalid => 1,
                ErrorKind::NotFound => 2,
                ErrorKind::Conflict => 3,
            });
            writer.block(error.message.as_bytes());
        }
    }
    writer.into_bytes()
}

/// The one value that `data` holds, and nothing after it.
pub fn decode(data: &[u8]) -> Result<LeafValue, String> {
    let mut reader = Reader { data, at: 0 };
    let value = reader.value(0)?;
    reader.end()?;
    Ok(value)
}

/// The arguments of a call.
pub fn decode_args(data: &[u8]) -> Result<Vec<LeafValue>, String> {
    match decode(data)? {
        LeafValue::List(args) => Ok(args),
        _ => Err("the arguments of a call are not a list".to_string()),
    }
}

/// The reply of a call. An error of a kind this SDK does not know is
/// `Internal`.
pub fn decode_reply(data: &[u8]) -> Result<Result<LeafValue, LeafError>, String> {
    let mut reader = Reader { data, at: 0 };
    let reply = match reader.byte()? {
        REPLY_OK => Ok(reader.value(0)?),
        REPLY_ERR => {
            let kind = match reader.byte()? {
                1 => ErrorKind::Invalid,
                2 => ErrorKind::NotFound,
                3 => ErrorKind::Conflict,
                _ => ErrorKind::Internal,
            };
            Err(LeafError::new(kind, reader.text()?))
        }
        other => return Err(format!("unknown reply tag {other}")),
    };
    reader.end()?;
    Ok(reply)
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn end(&self) -> Result<(), String> {
        if self.at == self.data.len() {
            Ok(())
        } else {
            Err(format!(
                "{} bytes after the end of the message",
                self.data.len() - self.at
            ))
        }
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.at
    }

    fn byte(&mut self) -> Result<u8, String> {
        let byte = *self
            .data
            .get(self.at)
            .ok_or_else(|| "the message ends early".to_string())?;
        self.at += 1;
        Ok(byte)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        if len > self.remaining() {
            return Err("the message ends early".to_string());
        }
        let slice = &self.data[self.at..self.at + len];
        self.at += len;
        Ok(slice)
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7f);
            if shift == 63 && bits > 1 {
                return Err("a varint above 64 bits".to_string());
            }
            n |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err("a varint above 64 bits".to_string())
    }

    /// A length or count of things that take at least one byte each.
    fn len(&mut self) -> Result<usize, String> {
        let len = self.varint()?;
        match usize::try_from(len) {
            Ok(len) if len <= self.remaining() => Ok(len),
            _ => Err("the message ends early".to_string()),
        }
    }

    fn block(&mut self) -> Result<&'a [u8], String> {
        let len = self.len()?;
        self.take(len)
    }

    fn text(&mut self) -> Result<String, String> {
        let bytes = self.block()?;
        std::str::from_utf8(bytes)
            .map(str::to_string)
            .map_err(|_| "a text that is not UTF-8".to_string())
    }

    fn value(&mut self, depth: usize) -> Result<LeafValue, String> {
        if depth > MAX_DEPTH {
            return Err(format!("values nested deeper than {MAX_DEPTH}"));
        }
        Ok(match self.byte()? {
            NULL => LeafValue::Null,
            FALSE => LeafValue::Bool(false),
            TRUE => LeafValue::Bool(true),
            INT => {
                let n = self.varint()?;
                LeafValue::Int(((n >> 1) as i64) ^ -((n & 1) as i64))
            }
            UINT => LeafValue::UInt(self.varint()?),
            FLOAT => {
                let bytes = self.take(8)?;
                let mut array = [0u8; 8];
                array.copy_from_slice(bytes);
                LeafValue::Float(f64::from_le_bytes(array))
            }
            STRING => LeafValue::String(self.text()?),
            BYTES => LeafValue::Bytes(self.block()?.to_vec()),
            LIST => {
                let count = self.len()?;
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(self.value(depth + 1)?);
                }
                LeafValue::List(items)
            }
            OBJECT => {
                let count = self.len()?;
                let mut fields = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = self.text()?;
                    fields.push((key, self.value(depth + 1)?));
                }
                LeafValue::Object(fields)
            }
            other => return Err(format!("unknown value tag {other}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator, so a failing case can be replayed.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    const EDGE_INTS: [i64; 9] = [0, 1, -1, 63, -64, 64, -65, i64::MAX, i64::MIN];
    const EDGE_FLOATS: [f64; 9] = [
        0.0,
        -0.0,
        1.5,
        -1e300,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    const TEXTS: [&str; 6] = ["", "a", "grüße", "日本語", "🦀 emoji", "line\nbreak\0nul"];

    fn value(rng: &mut Rng, depth: usize) -> LeafValue {
        let kinds = if depth > 4 { 9 } else { 11 };
        match rng.below(kinds) {
            0 => LeafValue::Null,
            1 => LeafValue::Bool(rng.below(2) == 1),
            2 => LeafValue::Int(EDGE_INTS[rng.below(EDGE_INTS.len() as u64) as usize]),
            3 => LeafValue::Int(rng.next() as i64),
            4 => LeafValue::UInt(rng.next() | (1 << 63)),
            5 => LeafValue::Float(EDGE_FLOATS[rng.below(EDGE_FLOATS.len() as u64) as usize]),
            6 => LeafValue::Float(f64::from_bits(rng.next())),
            7 => LeafValue::String(
                TEXTS[rng.below(TEXTS.len() as u64) as usize].repeat(rng.below(4) as usize),
            ),
            8 => LeafValue::Bytes((0..rng.below(300)).map(|_| rng.next() as u8).collect()),
            9 => LeafValue::List((0..rng.below(5)).map(|_| value(rng, depth + 1)).collect()),
            _ => LeafValue::Object(
                (0..rng.below(5))
                    .map(|i| {
                        (
                            format!("{}{i}", TEXTS[rng.below(TEXTS.len() as u64) as usize]),
                            value(rng, depth + 1),
                        )
                    })
                    .collect(),
            ),
        }
    }

    /// Equal with every `Float` compared by its bits, so `NaN` and `-0.0`
    /// count.
    fn same(a: &LeafValue, b: &LeafValue) -> bool {
        match (a, b) {
            (LeafValue::Float(x), LeafValue::Float(y)) => x.to_bits() == y.to_bits(),
            (LeafValue::List(xs), LeafValue::List(ys)) => {
                xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same(x, y))
            }
            (LeafValue::Object(xs), LeafValue::Object(ys)) => {
                xs.len() == ys.len()
                    && xs
                        .iter()
                        .zip(ys)
                        .all(|((kx, x), (ky, y))| kx == ky && same(x, y))
            }
            _ => a == b,
        }
    }

    #[test]
    fn every_value_comes_back_as_it_was_written() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for case in 0..5_000 {
            let original = value(&mut rng, 0);
            let decoded = decode(&encode(&original)).unwrap();
            assert!(same(&original, &decoded), "case {case}: {original:?}");
        }
    }

    #[test]
    fn empty_and_edge_values_come_back() {
        let values = [
            LeafValue::List(Vec::new()),
            LeafValue::Object(Vec::new()),
            LeafValue::Bytes(Vec::new()),
            LeafValue::String(String::new()),
            LeafValue::List(vec![LeafValue::List(vec![LeafValue::Null])]),
            LeafValue::Int(i64::MIN),
            LeafValue::UInt(u64::MAX),
        ];
        for original in values {
            assert_eq!(decode(&encode(&original)), Ok(original));
        }
    }

    #[test]
    fn large_bytes_are_one_raw_block() {
        let data: Vec<u8> = (0..1_048_576u32).map(|i| (i % 251) as u8).collect();
        let encoded = encode(&LeafValue::Bytes(data.clone()));

        assert_eq!(
            (encoded.len(), decode(&encoded)),
            (data.len() + 4, Ok(LeafValue::Bytes(data)))
        );
    }

    #[test]
    fn small_ints_take_two_bytes() {
        assert_eq!(
            [0, -1, 63, -64].map(|n| encode(&LeafValue::Int(n)).len()),
            [2; 4]
        );
    }

    #[test]
    fn arguments_come_back_as_a_list() {
        let args = vec![LeafValue::from("a"), LeafValue::Bytes(vec![1, 2])];

        assert_eq!(decode_args(&encode_args(&args)), Ok(args));
    }

    #[test]
    fn reply_of_an_error_keeps_its_kind() {
        let kinds = [
            ErrorKind::Internal,
            ErrorKind::Invalid,
            ErrorKind::NotFound,
            ErrorKind::Conflict,
        ];
        for kind in kinds {
            let reply = Err(LeafError::new(kind, "gone ✓"));
            assert_eq!(decode_reply(&encode_reply(&reply)), Ok(reply));
        }
    }

    #[test]
    fn reply_of_a_value_comes_back() {
        let reply = Ok(LeafValue::object([("n", LeafValue::Int(1))]));

        assert_eq!(decode_reply(&encode_reply(&reply)), Ok(reply));
    }

    #[test]
    fn truncated_message_is_an_error_at_every_cut() {
        let encoded = encode(&LeafValue::object([
            ("text", LeafValue::from("grüße")),
            ("data", LeafValue::Bytes(vec![7; 20])),
            ("n", LeafValue::Float(1.5)),
        ]));
        for cut in 0..encoded.len() {
            assert!(decode(&encoded[..cut]).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn random_garbage_never_panics() {
        let mut rng = Rng(42);
        for _ in 0..20_000 {
            let len = rng.below(40) as usize;
            let data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            let _ = decode(&data);
            let _ = decode_reply(&data);
        }
    }

    #[test]
    fn length_beyond_the_message_is_an_error_before_allocating() {
        let mut data = vec![LIST];
        data.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]);

        assert_eq!(decode(&data), Err("the message ends early".to_string()));
    }

    #[test]
    fn bytes_after_the_value_are_an_error() {
        assert_eq!(
            decode(&[NULL, NULL]),
            Err("1 bytes after the end of the message".to_string())
        );
    }

    #[test]
    fn nesting_beyond_the_limit_is_an_error() {
        let mut data = Vec::new();
        for _ in 0..=MAX_DEPTH + 1 {
            data.extend_from_slice(&[LIST, 1]);
        }
        data.push(NULL);

        assert!(decode(&data).unwrap_err().contains("nested deeper"));
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        assert_eq!(
            decode(&[STRING, 1, 0xff]),
            Err("a text that is not UTF-8".to_string())
        );
    }

    #[test]
    fn json_reads_bytes_as_numbers_and_whole_floats_as_integers() {
        let value = LeafValue::List(vec![
            LeafValue::Bytes(vec![0, 255]),
            LeafValue::Float(1.0),
            LeafValue::Float(1.5),
            LeafValue::Float(f64::NAN),
        ]);

        assert_eq!(value.to_json(), serde_json::json!([[0, 255], 1, 1.5, null]));
    }

    #[test]
    fn json_numbers_keep_their_kind() {
        let json = serde_json::json!([1, -1, u64::MAX, 2.5]);

        assert_eq!(
            LeafValue::from_json(&json),
            LeafValue::List(vec![
                LeafValue::Int(1),
                LeafValue::Int(-1),
                LeafValue::UInt(u64::MAX),
                LeafValue::Float(2.5),
            ])
        );
    }

    #[test]
    fn as_bytes_reads_a_list_of_numbers_too() {
        let list = LeafValue::List(vec![LeafValue::Int(1), LeafValue::Int(2)]);

        assert_eq!(list.as_bytes().as_deref(), Some(&[1u8, 2][..]));
    }
}
