//! `std/encoding`: ASN.1 values in DER (X.690) read into a `DerValue` tree
//! and written back byte for byte.

use std::sync::Arc;

use rsc_vm::time::{NANOS_PER_SECOND, civil_from_days, date_from_parts};
use rsc_vm::{EnumData, EnumVal, Value};

/// How deep sequences, sets and tagged values may nest.
const MAX_DEPTH: usize = 64;

const BOOLEAN: u64 = 1;
const INTEGER: u64 = 2;
const BIT_STRING: u64 = 3;
const OCTET_STRING: u64 = 4;
const NULL: u64 = 5;
const OBJECT_IDENTIFIER: u64 = 6;
const UTF8_STRING: u64 = 12;
const SEQUENCE: u64 = 16;
const SET: u64 = 17;
const PRINTABLE_STRING: u64 = 19;
const IA5_STRING: u64 = 22;
const UTC_TIME: u64 = 23;
const GENERALIZED_TIME: u64 = 24;

const UNIVERSAL: u8 = 0;
const CONTEXT: u8 = 2;

struct Element<'a> {
    class: u8,
    constructed: bool,
    number: u64,
    content: &'a [u8],
    content_at: usize,
    end: usize,
}

/// The one value `data` holds; bytes after it are an error.
pub(crate) fn parse_der(data: &[u8]) -> Result<Value, String> {
    if data.is_empty() {
        return Err("the data is empty; DER holds one value".to_string());
    }
    let (value, end) = parse_at(data, 0, 0)?;
    if end != data.len() {
        return Err(format!(
            "{} bytes follow the value that ends at byte {end}; DER holds one value",
            data.len() - end
        ));
    }
    Ok(value)
}

fn read_element(data: &[u8], at: usize) -> Result<Element<'_>, String> {
    let cut = || format!("at byte {at}: the data ends inside a value");
    let mut pos = at;
    let first = *data.get(pos).ok_or_else(cut)?;
    pos += 1;
    let class = first >> 6;
    let constructed = first & 0x20 != 0;
    let mut number = u64::from(first & 0x1f);
    if number == 0x1f {
        number = 0;
        let mut digits = 0;
        loop {
            let byte = *data.get(pos).ok_or_else(cut)?;
            pos += 1;
            if digits == 0 && byte == 0x80 {
                return Err(format!(
                    "at byte {at}: a tag number with a leading zero digit is not DER"
                ));
            }
            digits += 1;
            if digits > 4 {
                return Err(format!("at byte {at}: the tag number is too large"));
            }
            number = (number << 7) | u64::from(byte & 0x7f);
            if byte & 0x80 == 0 {
                break;
            }
        }
        if number < 0x1f {
            return Err(format!(
                "at byte {at}: tag number {number} is written in one byte in DER"
            ));
        }
    }
    let length_byte = *data.get(pos).ok_or_else(cut)?;
    pos += 1;
    let length = if length_byte < 0x80 {
        usize::from(length_byte)
    } else if length_byte == 0x80 {
        return Err(format!(
            "at byte {at}: a value of indefinite length is BER, not DER"
        ));
    } else {
        let count = usize::from(length_byte & 0x7f);
        if count > 4 {
            return Err(format!("at byte {at}: the length is too large"));
        }
        let bytes = data.get(pos..pos + count).ok_or_else(cut)?;
        pos += count;
        if bytes[0] == 0 {
            return Err(format!(
                "at byte {at}: a length with a leading zero byte is not DER"
            ));
        }
        let length = bytes
            .iter()
            .fold(0usize, |value, &byte| (value << 8) | usize::from(byte));
        if length < 0x80 {
            return Err(format!(
                "at byte {at}: a length below 128 is written in one byte in DER"
            ));
        }
        length
    };
    let end = pos
        .checked_add(length)
        .filter(|&end| end <= data.len())
        .ok_or_else(cut)?;
    Ok(Element {
        class,
        constructed,
        number,
        content: &data[pos..end],
        content_at: pos,
        end,
    })
}

fn parse_at(data: &[u8], at: usize, depth: usize) -> Result<(Value, usize), String> {
    let element = read_element(data, at)?;
    let value = match element.class {
        UNIVERSAL => universal(data, at, &element, depth)?,
        CONTEXT if element.constructed => tuple_struct(
            "Tagged",
            vec![
                ("number", Value::Int(element.number as i64)),
                ("children", children(data, &element, depth)?),
            ],
        ),
        CONTEXT => tuple_struct(
            "TaggedBytes",
            vec![
                ("number", Value::Int(element.number as i64)),
                ("data", bytes(element.content.to_vec())),
            ],
        ),
        _ => variant("Raw", vec![bytes(data[at..element.end].to_vec())]),
    };
    Ok((value, element.end))
}

fn children(data: &[u8], element: &Element<'_>, depth: usize) -> Result<Value, String> {
    if depth + 1 > MAX_DEPTH {
        return Err(format!(
            "at byte {}: values nest more than {MAX_DEPTH} deep",
            element.content_at
        ));
    }
    let mut items = Vec::new();
    let mut pos = element.content_at;
    while pos < element.end {
        let (value, end) = parse_at(&data[..element.end], pos, depth + 1)?;
        items.push(value);
        pos = end;
    }
    Ok(Value::List(Arc::new(items)))
}

fn universal(data: &[u8], at: usize, element: &Element<'_>, depth: usize) -> Result<Value, String> {
    let content = element.content;
    let wrong = |what: &str| format!("at byte {at}: {what}");
    let modeled = matches!(
        element.number,
        BOOLEAN
            | INTEGER
            | BIT_STRING
            | OCTET_STRING
            | NULL
            | OBJECT_IDENTIFIER
            | UTF8_STRING
            | PRINTABLE_STRING
            | IA5_STRING
            | UTC_TIME
            | GENERALIZED_TIME
    );
    if modeled && element.constructed {
        return Err(wrong("a constructed string or number is BER, not DER"));
    }
    if matches!(element.number, SEQUENCE | SET) && !element.constructed {
        return Err(wrong("a SEQUENCE or SET is constructed"));
    }
    let text = |name: &str| {
        std::str::from_utf8(content)
            .map(str::to_string)
            .map_err(|_| wrong(&format!("the {name} is not UTF-8")))
    };
    Ok(match element.number {
        BOOLEAN => match content {
            [0x00] => variant("Boolean", vec![Value::Bool(false)]),
            [0xff] => variant("Boolean", vec![Value::Bool(true)]),
            _ => return Err(wrong("a BOOLEAN is the byte 00 or FF in DER")),
        },
        INTEGER => {
            if content.is_empty() {
                return Err(wrong("an INTEGER has at least one byte"));
            }
            if content.len() > 1
                && ((content[0] == 0 && content[1] < 0x80)
                    || (content[0] == 0xff && content[1] >= 0x80))
            {
                return Err(wrong("an INTEGER with a needless leading byte is not DER"));
            }
            if content.len() <= 8 {
                let unsigned = content
                    .iter()
                    .fold(0u64, |value, &byte| (value << 8) | u64::from(byte));
                let shift = 64 - content.len() as u32 * 8;
                let value = if shift == 0 {
                    unsigned as i64
                } else {
                    ((unsigned << shift) as i64) >> shift
                };
                variant("Integer", vec![Value::Int(value)])
            } else {
                variant("BigInteger", vec![bytes(content.to_vec())])
            }
        }
        BIT_STRING => {
            let Some((&unused, bits)) = content.split_first() else {
                return Err(wrong("a BIT STRING has at least one byte"));
            };
            if unused > 7 || (bits.is_empty() && unused != 0) {
                return Err(wrong(
                    "a BIT STRING leaves 0 to 7 bits of its last byte unused",
                ));
            }
            if let Some(&last) = bits.last()
                && last & ((1u8 << unused) - 1) != 0
            {
                return Err(wrong("the unused bits of a BIT STRING are zero in DER"));
            }
            tuple_struct(
                "BitString",
                vec![
                    ("data", bytes(bits.to_vec())),
                    (
                        "length",
                        Value::Int((bits.len() * 8 - usize::from(unused)) as i64),
                    ),
                ],
            )
        }
        OCTET_STRING => variant("OctetString", vec![bytes(content.to_vec())]),
        NULL if content.is_empty() => variant("Null", Vec::new()),
        NULL => return Err(wrong("a NULL has no content")),
        OBJECT_IDENTIFIER => variant(
            "ObjectIdentifier",
            vec![string(read_oid(content).map_err(|e| wrong(&e))?)],
        ),
        UTF8_STRING => variant("Utf8String", vec![string(text("UTF8String")?)]),
        PRINTABLE_STRING => {
            let value = text("PrintableString")?;
            if let Some(c) = value.chars().find(|&c| !is_printable(c)) {
                return Err(wrong(&format!("{c:?} is not allowed in a PrintableString")));
            }
            variant("PrintableString", vec![string(value)])
        }
        IA5_STRING => {
            if !content.is_ascii() {
                return Err(wrong("an IA5String holds ASCII only"));
            }
            variant("Ia5String", vec![string(text("IA5String")?)])
        }
        UTC_TIME => variant(
            "UtcTime",
            vec![Value::DateTime(
                read_utc_time(content).map_err(|e| wrong(&e))?,
            )],
        ),
        GENERALIZED_TIME => variant(
            "GeneralizedTime",
            vec![Value::DateTime(
                read_generalized_time(content).map_err(|e| wrong(&e))?,
            )],
        ),
        SEQUENCE => variant("Sequence", vec![children(data, element, depth)?]),
        SET => variant("Set", vec![children(data, element, depth)?]),
        _ => variant("Raw", vec![bytes(data[at..element.end].to_vec())]),
    })
}

fn is_printable(c: char) -> bool {
    c.is_ascii_alphanumeric() || " '()+,-./:=?*&".contains(c)
}

fn read_oid(content: &[u8]) -> Result<String, String> {
    if content.is_empty() {
        return Err("an OBJECT IDENTIFIER has at least one byte".to_string());
    }
    let mut arcs: Vec<u64> = Vec::new();
    let mut value: u64 = 0;
    let mut started = false;
    for (i, &byte) in content.iter().enumerate() {
        if !started && byte == 0x80 {
            return Err("an OBJECT IDENTIFIER arc with a leading zero digit is not DER".into());
        }
        started = true;
        if value > u64::MAX >> 7 {
            return Err("an OBJECT IDENTIFIER arc is too large".into());
        }
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            arcs.push(value);
            value = 0;
            started = false;
        } else if i + 1 == content.len() {
            return Err("the OBJECT IDENTIFIER ends inside an arc".into());
        }
    }
    let first = arcs[0];
    let (a, b) = if first < 80 {
        (first / 40, first % 40)
    } else {
        (2, first - 80)
    };
    let mut text = format!("{a}.{b}");
    for arc in &arcs[1..] {
        text.push_str(&format!(".{arc}"));
    }
    Ok(text)
}

fn digits(text: &[u8], from: usize, count: usize) -> Option<i64> {
    let part = text.get(from..from + count)?;
    part.iter().try_fold(0i64, |value, &c| {
        c.is_ascii_digit().then(|| value * 10 + i64::from(c - b'0'))
    })
}

fn instant(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Option<i128> {
    let days = date_from_parts(year, month, day)?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(i128::from(seconds) * NANOS_PER_SECOND)
}

fn read_utc_time(text: &[u8]) -> Result<i128, String> {
    let wrong = || "a UTCTime is `YYMMDDHHMMSSZ` in DER".to_string();
    if text.len() != 13 || text[12] != b'Z' {
        return Err(wrong());
    }
    let year = digits(text, 0, 2).ok_or_else(wrong)?;
    let year = if year < 50 { 2000 + year } else { 1900 + year };
    let part = |at| digits(text, at, 2).ok_or_else(wrong);
    instant(year, part(2)?, part(4)?, part(6)?, part(8)?, part(10)?).ok_or_else(wrong)
}

fn read_generalized_time(text: &[u8]) -> Result<i128, String> {
    let wrong = || "a GeneralizedTime is `YYYYMMDDHHMMSS[.fff]Z` in DER".to_string();
    if text.len() < 15 || text.last() != Some(&b'Z') {
        return Err(wrong());
    }
    let part = |at| digits(text, at, 2).ok_or_else(wrong);
    let year = digits(text, 0, 4).ok_or_else(wrong)?;
    let mut nanos: i128 = 0;
    let rest = &text[14..text.len() - 1];
    if !rest.is_empty() {
        let fraction = rest.strip_prefix(b".").ok_or_else(wrong)?;
        if fraction.is_empty()
            || fraction.len() > 9
            || fraction.last() == Some(&b'0')
            || !fraction.iter().all(u8::is_ascii_digit)
        {
            return Err(wrong());
        }
        for (i, &c) in fraction.iter().enumerate() {
            nanos += i128::from(c - b'0') * 10i128.pow(8 - i as u32);
        }
    }
    let at = instant(year, part(4)?, part(6)?, part(8)?, part(10)?, part(12)?).ok_or_else(wrong)?;
    Ok(at + nanos)
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}

fn bytes(data: Vec<u8>) -> Value {
    Value::Bytes(Arc::new(data))
}

fn variant(name: &str, data: Vec<Value>) -> Value {
    Value::Enum(Arc::new(EnumVal {
        enum_name: "DerValue".to_string(),
        variant: name.to_string(),
        data: if data.is_empty() {
            EnumData::Unit
        } else {
            EnumData::Tuple(data)
        },
    }))
}

fn tuple_struct(name: &str, fields: Vec<(&str, Value)>) -> Value {
    Value::Enum(Arc::new(EnumVal {
        enum_name: "DerValue".to_string(),
        variant: name.to_string(),
        data: EnumData::Struct(
            fields
                .into_iter()
                .map(|(field, value)| (field.to_string(), value))
                .collect(),
        ),
    }))
}

/// The DER bytes of a `DerValue`.
pub(crate) fn build_der(value: &Value) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    write_value(value, 0, &mut out)?;
    Ok(out)
}

fn write_header(class: u8, constructed: bool, number: u64, length: usize, out: &mut Vec<u8>) {
    let first = (class << 6) | if constructed { 0x20 } else { 0 };
    if number < 0x1f {
        out.push(first | number as u8);
    } else {
        out.push(first | 0x1f);
        out.extend(base128(number));
    }
    if length < 0x80 {
        out.push(length as u8);
    } else {
        let all = (length as u64).to_be_bytes();
        let skip = all.iter().take_while(|&&byte| byte == 0).count();
        out.push(0x80 | (8 - skip) as u8);
        out.extend_from_slice(&all[skip..]);
    }
}

fn base128(mut n: u64) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 {
        out.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    out.reverse();
    out
}

fn write_primitive(number: u64, content: &[u8], out: &mut Vec<u8>) {
    write_header(UNIVERSAL, false, number, content.len(), out);
    out.extend_from_slice(content);
}

fn write_children(
    class: u8,
    number: u64,
    items: &Value,
    depth: usize,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    if depth + 1 > MAX_DEPTH {
        return Err(format!("values nest more than {MAX_DEPTH} deep"));
    }
    let Value::List(items) = items else {
        return Err("children are a `List<DerValue>`".to_string());
    };
    let mut content = Vec::new();
    for item in items.iter() {
        write_value(item, depth + 1, &mut content)?;
    }
    write_header(class, true, number, content.len(), out);
    out.extend(content);
    Ok(())
}

fn tag_number(value: &Value) -> Result<u64, String> {
    match value {
        Value::Int(n) if (0..=0x0fff_ffff).contains(n) => Ok(*n as u64),
        Value::Int(n) => Err(format!(
            "the tag number {n} is outside 0 to {}",
            0x0fff_ffff
        )),
        _ => Err("a tag number is an `Int`".to_string()),
    }
}

fn write_value(value: &Value, depth: usize, out: &mut Vec<u8>) -> Result<(), String> {
    let Value::Enum(value) = value else {
        return Err("`encoding::build_der` expects a `DerValue`".to_string());
    };
    let one = || match &value.data {
        EnumData::Tuple(items) => items.first(),
        _ => None,
    };
    let field = |name: &str| match &value.data {
        EnumData::Struct(fields) => fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value),
        _ => None,
    };
    let shape = || format!("`DerValue::{}` holds the wrong type", value.variant);
    match (value.variant.as_str(), one()) {
        ("Boolean", Some(Value::Bool(b))) => {
            write_primitive(BOOLEAN, &[if *b { 0xff } else { 0x00 }], out);
        }
        ("Integer", Some(Value::Int(n))) => {
            write_primitive(INTEGER, &minimal(&n.to_be_bytes()), out)
        }
        ("BigInteger", Some(Value::Bytes(data))) => {
            if data.is_empty() {
                return Err("a `BigInteger` holds at least one byte".to_string());
            }
            let content = minimal(data);
            if content.len() != data.len() {
                return Err(
                    "a `BigInteger` has no needless leading `00` or `ff` byte; a `00` comes first only when the next byte is 80 or more"
                        .to_string(),
                );
            }
            if content.len() <= 8 {
                return Err(
                    "the number of this `BigInteger` fits an `Int`; write it as `DerValue::Integer(n)`"
                        .to_string(),
                );
            }
            write_primitive(INTEGER, &content, out);
        }
        ("BitString", _) => {
            let (Some(Value::Bytes(data)), Some(Value::Int(length))) =
                (field("data"), field("length"))
            else {
                return Err(shape());
            };
            let unused = (data.len() as i64) * 8 - length;
            if !(0..=7).contains(&unused) || (data.is_empty() && unused != 0) {
                return Err(format!(
                    "a `BitString` of {} bytes has a `length` of {} to {} bits, not {length}",
                    data.len(),
                    (data.len() as i64 * 8 - 7).max(0),
                    data.len() * 8
                ));
            }
            if let Some(&last) = data.last()
                && last & ((1u8 << unused) - 1) != 0
            {
                return Err("the bits of a `BitString` after `length` are zero".to_string());
            }
            let mut content = vec![unused as u8];
            content.extend_from_slice(data);
            write_primitive(BIT_STRING, &content, out);
        }
        ("OctetString", Some(Value::Bytes(data))) => write_primitive(OCTET_STRING, data, out),
        ("Null", None) => write_primitive(NULL, &[], out),
        ("ObjectIdentifier", Some(Value::String(text))) => {
            write_primitive(OBJECT_IDENTIFIER, &oid_bytes(text)?, out);
        }
        ("Utf8String", Some(Value::String(text))) => {
            write_primitive(UTF8_STRING, text.as_bytes(), out);
        }
        ("PrintableString", Some(Value::String(text))) => {
            if let Some(c) = text.chars().find(|&c| !is_printable(c)) {
                return Err(format!(
                    "{c:?} is not allowed in a `PrintableString`; use `DerValue::Utf8String`"
                ));
            }
            write_primitive(PRINTABLE_STRING, text.as_bytes(), out);
        }
        ("Ia5String", Some(Value::String(text))) => {
            if !text.is_ascii() {
                return Err(
                    "an `Ia5String` holds ASCII only; use `DerValue::Utf8String`".to_string(),
                );
            }
            write_primitive(IA5_STRING, text.as_bytes(), out);
        }
        ("UtcTime", Some(Value::DateTime(at))) => {
            write_primitive(UTC_TIME, utc_time_text(*at)?.as_bytes(), out);
        }
        ("GeneralizedTime", Some(Value::DateTime(at))) => {
            write_primitive(
                GENERALIZED_TIME,
                generalized_time_text(*at)?.as_bytes(),
                out,
            );
        }
        ("Sequence", Some(items)) => write_children(UNIVERSAL, SEQUENCE, items, depth, out)?,
        ("Set", Some(items)) => write_children(UNIVERSAL, SET, items, depth, out)?,
        ("Tagged", _) => {
            let (Some(number), Some(items)) = (field("number"), field("children")) else {
                return Err(shape());
            };
            write_children(CONTEXT, tag_number(number)?, items, depth, out)?;
        }
        ("TaggedBytes", _) => {
            let (Some(number), Some(Value::Bytes(data))) = (field("number"), field("data")) else {
                return Err(shape());
            };
            write_header(CONTEXT, false, tag_number(number)?, data.len(), out);
            out.extend_from_slice(data);
        }
        ("Raw", Some(Value::Bytes(data))) => {
            let element = read_element(data, 0)
                .map_err(|e| format!("a `Raw` value holds one DER element: {e}"))?;
            if element.end != data.len() {
                return Err("a `Raw` value holds exactly one DER element".to_string());
            }
            if element.class == CONTEXT
                || (element.class == UNIVERSAL
                    && matches!(
                        element.number,
                        BOOLEAN
                            | INTEGER
                            | BIT_STRING
                            | OCTET_STRING
                            | NULL
                            | OBJECT_IDENTIFIER
                            | UTF8_STRING
                            | SEQUENCE
                            | SET
                            | PRINTABLE_STRING
                            | IA5_STRING
                            | UTC_TIME
                            | GENERALIZED_TIME
                    ))
            {
                return Err(
                    "a `Raw` value is for a type `DerValue` has no variant of; write this one with its own variant"
                        .to_string(),
                );
            }
            out.extend_from_slice(data);
        }
        _ => return Err(shape()),
    }
    Ok(())
}

/// Two's complement bytes without the leading bytes that repeat the sign.
fn minimal(data: &[u8]) -> Vec<u8> {
    let mut start = 0;
    while start + 1 < data.len()
        && ((data[start] == 0 && data[start + 1] < 0x80)
            || (data[start] == 0xff && data[start + 1] >= 0x80))
    {
        start += 1;
    }
    data[start..].to_vec()
}

fn oid_bytes(text: &str) -> Result<Vec<u8>, String> {
    let wrong =
        || format!("`{text}` is no object identifier; one is written like `1.2.840.113549`");
    let arcs: Vec<u64> = text
        .split('.')
        .map(|arc| {
            if arc.is_empty()
                || !arc.bytes().all(|c| c.is_ascii_digit())
                || (arc.len() > 1 && arc.starts_with('0'))
            {
                None
            } else {
                arc.parse().ok()
            }
        })
        .collect::<Option<_>>()
        .ok_or_else(wrong)?;
    if arcs.len() < 2 || arcs[0] > 2 || (arcs[0] < 2 && arcs[1] > 39) {
        return Err(wrong());
    }
    let first = (arcs[0] * 40).checked_add(arcs[1]).ok_or_else(wrong)?;
    let mut out = base128(first);
    for &arc in &arcs[2..] {
        out.extend(base128(arc));
    }
    Ok(out)
}

/// Year, month, day, hour, minute, second and nanoseconds of an instant.
fn civil(at: i128) -> Option<(i64, i64, i64, i64, i64, i64, i128)> {
    let seconds = i64::try_from(at.div_euclid(NANOS_PER_SECOND)).ok()?;
    let nanos = at.rem_euclid(NANOS_PER_SECOND);
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400);
    Some((
        year,
        month,
        day,
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60,
        nanos,
    ))
}

fn utc_time_text(at: i128) -> Result<String, String> {
    let (year, month, day, hour, minute, second, nanos) =
        civil(at).ok_or("the time is out of range")?;
    if !(1950..=2049).contains(&year) {
        return Err(format!(
            "a `UtcTime` is in the years 1950 to 2049, not {year}; use `DerValue::GeneralizedTime`"
        ));
    }
    if nanos != 0 {
        return Err("a `UtcTime` holds whole seconds; use `DerValue::GeneralizedTime`".to_string());
    }
    Ok(format!(
        "{:02}{month:02}{day:02}{hour:02}{minute:02}{second:02}Z",
        year % 100
    ))
}

fn generalized_time_text(at: i128) -> Result<String, String> {
    let (year, month, day, hour, minute, second, nanos) =
        civil(at).ok_or("the time is out of range")?;
    if !(0..=9999).contains(&year) {
        return Err(format!(
            "a `GeneralizedTime` is in the years 0 to 9999, not {year}"
        ));
    }
    let mut text = format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}");
    if nanos != 0 {
        let fraction = format!("{nanos:09}");
        text.push('.');
        text.push_str(fraction.trim_end_matches('0'));
    }
    text.push('Z');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(hex: &[u8]) -> Vec<u8> {
        build_der(&parse_der(hex).unwrap()).unwrap()
    }

    #[test]
    fn integers_round_trip_at_the_edges_of_an_int() {
        for n in [0i64, 1, -1, 127, 128, -128, -129, i64::MAX, i64::MIN] {
            let mut der = Vec::new();
            write_primitive(INTEGER, &minimal(&n.to_be_bytes()), &mut der);

            assert_eq!(round_trip(&der), der, "{n}");
        }
    }

    #[test]
    fn object_identifier_reads_as_dotted_text_and_back() {
        let der = [
            0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b,
        ];
        let value = parse_der(&der).unwrap();

        assert_eq!(
            (value.to_string(), round_trip(&der)),
            (
                "DerValue::ObjectIdentifier(\"1.2.840.113549.1.1.11\")".to_string(),
                der.to_vec()
            )
        );
    }

    #[test]
    fn generalized_time_keeps_its_fraction() {
        let mut der = vec![0x18, 0x13];
        der.extend_from_slice(b"20260102030405.25Z");
        der[1] = (der.len() - 2) as u8;

        assert_eq!(round_trip(&der), der);
    }

    #[test]
    fn indefinite_length_is_refused() {
        let error = parse_der(&[0x30, 0x80, 0x00, 0x00]).unwrap_err();

        assert!(error.contains("indefinite length"), "{error}");
    }
}
