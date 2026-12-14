//! The values of the contract as the code of this leaf handles them, and
//! how they cross the boundary to `rsc` as JSON: `Bytes` as a list of
//! numbers, a `DateTime` as RFC 3339 text in UTC, an enum without data as
//! the name of its variant, a struct as an object and `None` as `null`.
//!
//! JSON alone does not say whether a list is `Bytes` or a `List`, or text a
//! `String`, a `DateTime` or a variant, so an argument is read with the
//! [`Shape`] its parameter has in `contract.rsx`.

use std::fmt;
use std::sync::Arc;

use rsc_leaf_sdk::serde_json::{self, Map, Value as Json};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Unit,
    Bool(bool),
    Int(i64),
    String(Arc<String>),
    Bytes(Arc<Vec<u8>>),
    /// Nanoseconds since 1970-01-01 in UTC.
    DateTime(i128),
    List(Arc<Vec<Value>>),
    Option(Option<Box<Value>>),
    Struct(Arc<StructVal>),
    Enum(Arc<EnumVal>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StructVal {
    pub(crate) name: String,
    pub(crate) fields: Vec<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EnumVal {
    pub(crate) enum_name: String,
    pub(crate) variant: String,
    pub(crate) data: EnumData,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EnumData {
    Unit,
}

/// The type of a parameter or a field, as far as reading its JSON needs it.
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    Bool,
    Int,
    String,
    Bytes,
    DateTime,
    /// An enum without data, by name.
    Enum(&'static str),
    List(&'static Shape),
    Option(&'static Shape),
    /// A struct, by name, with its fields.
    Struct(&'static str, &'static [(&'static str, Shape)]),
}

const KEY_FIELDS: &[(&str, Shape)] = &[("kind", Shape::Enum("KeyKind")), ("der", Shape::Bytes)];
pub(crate) const PRIVATE_KEY: Shape = Shape::Struct("PrivateKey", KEY_FIELDS);
pub(crate) const PUBLIC_KEY: Shape = Shape::Struct("PublicKey", KEY_FIELDS);
pub(crate) const MLKEM_KEY: Shape = Shape::Struct(
    "MlKemKey",
    &[("params", Shape::Enum("MlKem")), ("seed", Shape::Bytes)],
);
const STRINGS: Shape = Shape::List(&Shape::String);
/// A `Certificate` or a `Crl` is read from its `der` alone: the other
/// fields are what the bytes say.
pub(crate) const CERTIFICATE: Shape = Shape::Struct("Certificate", &[("der", Shape::Bytes)]);
pub(crate) const CERTIFICATE_TEMPLATE: Shape = Shape::Struct(
    "CertificateTemplate",
    &[
        ("subject", Shape::String),
        ("serial", Shape::String),
        ("not_before", Shape::DateTime),
        ("not_after", Shape::DateTime),
        ("dns_names", STRINGS),
        ("email_addresses", STRINGS),
        ("ip_addresses", STRINGS),
        ("uris", STRINGS),
        ("is_ca", Shape::Bool),
        ("key_usages", Shape::List(&Shape::Enum("KeyUsage"))),
        (
            "extended_key_usages",
            Shape::List(&Shape::Enum("ExtendedKeyUsage")),
        ),
    ],
);
pub(crate) const REVOKED_CERTIFICATE: Shape = Shape::Struct(
    "RevokedCertificate",
    &[("serial", Shape::String), ("revoked_at", Shape::DateTime)],
);
pub(crate) const CRL: Shape = Shape::Struct("Crl", &[("der", Shape::Bytes)]);

impl Value {
    /// The value `json` holds as a value of `shape`.
    pub(crate) fn from_json(json: &Json, shape: Shape) -> Result<Value, String> {
        let wrong = |what: &str| format!("expected {what}, got {json}");
        Ok(match shape {
            Shape::Bool => Value::Bool(json.as_bool().ok_or_else(|| wrong("a `Bool`"))?),
            Shape::Int => Value::Int(json.as_i64().ok_or_else(|| wrong("an `Int`"))?),
            Shape::String => Value::String(Arc::new(
                json.as_str()
                    .ok_or_else(|| wrong("a `String`"))?
                    .to_string(),
            )),
            Shape::Bytes => {
                let bytes = json
                    .as_array()
                    .and_then(|items| {
                        items
                            .iter()
                            .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                            .collect::<Option<Vec<u8>>>()
                    })
                    .ok_or_else(|| wrong("`Bytes`"))?;
                Value::Bytes(Arc::new(bytes))
            }
            Shape::DateTime => {
                let text = json.as_str().ok_or_else(|| wrong("a `DateTime`"))?;
                Value::DateTime(parse_date_time(text).ok_or_else(|| wrong("a `DateTime`"))?)
            }
            Shape::Enum(name) => Value::Enum(Arc::new(EnumVal {
                enum_name: name.to_string(),
                variant: json
                    .as_str()
                    .ok_or_else(|| wrong(&format!("a `{name}`")))?
                    .to_string(),
                data: EnumData::Unit,
            })),
            Shape::List(item) => Value::List(Arc::new(
                json.as_array()
                    .ok_or_else(|| wrong("a `List`"))?
                    .iter()
                    .map(|element| Value::from_json(element, *item))
                    .collect::<Result<_, _>>()?,
            )),
            Shape::Option(inner) => match json {
                Json::Null => Value::Option(None),
                some => Value::Option(Some(Box::new(Value::from_json(some, *inner)?))),
            },
            Shape::Struct(name, fields) => {
                let object = json
                    .as_object()
                    .ok_or_else(|| wrong(&format!("a `{name}`")))?;
                Value::Struct(Arc::new(StructVal {
                    name: name.to_string(),
                    fields: fields
                        .iter()
                        .map(|(field, shape)| {
                            let value = object.get(*field).unwrap_or(&Json::Null);
                            Value::from_json(value, *shape)
                                .map(|value| (field.to_string(), value))
                                .map_err(|e| format!("`{name}.{field}`: {e}"))
                        })
                        .collect::<Result<_, _>>()?,
                }))
            }
        })
    }

    pub(crate) fn to_json(&self) -> Json {
        match self {
            Value::Unit | Value::Option(None) => Json::Null,
            Value::Bool(flag) => Json::Bool(*flag),
            Value::Int(n) => Json::from(*n),
            Value::String(text) => Json::String(text.to_string()),
            Value::Bytes(bytes) => Json::from(bytes.as_slice()),
            Value::DateTime(at) => Json::String(format_date_time(*at)),
            Value::List(items) => Json::Array(items.iter().map(Value::to_json).collect()),
            Value::Option(Some(value)) => value.to_json(),
            Value::Struct(record) => Json::Object(
                record
                    .fields
                    .iter()
                    .map(|(name, value)| (name.clone(), value.to_json()))
                    .collect::<Map<String, Json>>(),
            ),
            Value::Enum(variant) => Json::String(variant.variant.clone()),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Enum(variant) => write!(f, "{}::{}", variant.enum_name, variant.variant),
            Value::Struct(record) => write!(f, "a `{}`", record.name),
            other => write!(
                f,
                "{}",
                serde_json::to_string(&other.to_json()).unwrap_or_default()
            ),
        }
    }
}

fn parse_date_time(text: &str) -> Option<i128> {
    time::OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(time::OffsetDateTime::unix_timestamp_nanos)
}

fn format_date_time(at: i128) -> String {
    time::OffsetDateTime::from_unix_timestamp_nanos(at)
        .ok()
        .and_then(|date| {
            date.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_time_crosses_as_rfc_3339_text_and_back() {
        let at = Value::DateTime(1_700_000_000_123_000_000);

        assert_eq!(Value::from_json(&at.to_json(), Shape::DateTime), Ok(at));
    }

    #[test]
    fn a_missing_optional_field_is_none() {
        let json = serde_json::json!({ "serial": "01" });

        assert_eq!(
            Value::from_json(&json["revoked_at"], Shape::Option(&Shape::DateTime)),
            Ok(Value::Option(None))
        );
    }
}
