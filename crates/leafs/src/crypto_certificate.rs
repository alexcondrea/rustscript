//! X.509 certificates (RFC 5280) in `std/crypto`: what a certificate says
//! as a `Certificate` value, and whether one issued another.

use std::sync::Arc;

use der::{Decode, Encode, Header, Reader, SliceReader};
use rsc_vm::{StructVal, Value};
use spki::ObjectIdentifier;
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::ext::pkix::{BasicConstraints, SubjectAltName};

use crate::crypto_keys::{Public, public_value};

const SUBJECT_ALT_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.17");
const BASIC_CONSTRAINTS: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.19");

/// A certificate read from its DER bytes, with the bytes it signs.
pub(crate) struct Parsed {
    certificate: x509_cert::Certificate,
    signed: Vec<u8>,
    der: Vec<u8>,
}

pub(crate) fn parse(der: &[u8]) -> Result<Parsed, String> {
    let certificate = x509_cert::Certificate::from_der(der)
        .map_err(|e| format!("the bytes are no X.509 certificate in DER: {e}"))?;
    let signed =
        signed_bytes(der).map_err(|e| format!("the bytes are no X.509 certificate in DER: {e}"))?;
    Ok(Parsed {
        certificate,
        signed,
        der: der.to_vec(),
    })
}

/// The `tbsCertificate` as it stands in `der`, which the signature covers.
fn signed_bytes(der: &[u8]) -> der::Result<Vec<u8>> {
    let mut reader = SliceReader::new(der)?;
    Header::decode(&mut reader)?;
    Ok(reader.tlv_bytes()?.to_vec())
}

/// The certificate a `Certificate` value holds in its `der` field.
pub(crate) fn of_value(value: &Value) -> Result<Result<Parsed, String>, String> {
    let Value::Struct(certificate) = value else {
        return Err(format!("expected a `Certificate`, got {value}"));
    };
    match certificate.fields.iter().find(|(name, _)| name == "der") {
        Some((_, Value::Bytes(der))) => Ok(parse(der)),
        _ => Err("a `Certificate` has `der: Bytes`".to_string()),
    }
}

impl Parsed {
    pub(crate) fn to_value(&self) -> Value {
        let tbs = &self.certificate.tbs_certificate;
        let mut dns_names = Vec::new();
        let mut email_addresses = Vec::new();
        let mut ip_addresses = Vec::new();
        let mut uris = Vec::new();
        for name in self.alt_names() {
            match name {
                GeneralName::DnsName(name) => dns_names.push(name.to_string()),
                GeneralName::Rfc822Name(name) => email_addresses.push(name.to_string()),
                GeneralName::UniformResourceIdentifier(uri) => uris.push(uri.to_string()),
                GeneralName::IpAddress(ip) => {
                    if let Some(ip) = ip_text(ip.as_bytes()) {
                        ip_addresses.push(ip);
                    }
                }
                _ => {}
            }
        }
        let public_key = tbs
            .subject_public_key_info
            .to_der()
            .ok()
            .and_then(|der| Public::from_der(&der).ok())
            .map(|key| Box::new(public_value(&key)));
        let text = |text: String| Value::String(Arc::new(text));
        let texts =
            |items: Vec<String>| Value::List(Arc::new(items.into_iter().map(text).collect()));
        Value::Struct(Arc::new(StructVal {
            name: "Certificate".to_string(),
            fields: vec![
                ("subject".to_string(), text(tbs.subject.to_string())),
                ("issuer".to_string(), text(tbs.issuer.to_string())),
                (
                    "serial".to_string(),
                    text(hex(tbs.serial_number.as_bytes())),
                ),
                (
                    "not_before".to_string(),
                    date_time(tbs.validity.not_before.to_unix_duration()),
                ),
                (
                    "not_after".to_string(),
                    date_time(tbs.validity.not_after.to_unix_duration()),
                ),
                ("dns_names".to_string(), texts(dns_names)),
                ("email_addresses".to_string(), texts(email_addresses)),
                ("ip_addresses".to_string(), texts(ip_addresses)),
                ("uris".to_string(), texts(uris)),
                ("is_ca".to_string(), Value::Bool(self.is_ca())),
                ("public_key".to_string(), Value::Option(public_key)),
                ("der".to_string(), Value::Bytes(Arc::new(self.der.clone()))),
            ],
        }))
    }

    fn extension<T: for<'a> Decode<'a>>(&self, oid: ObjectIdentifier) -> Option<T> {
        self.certificate
            .tbs_certificate
            .extensions
            .iter()
            .flatten()
            .find(|extension| extension.extn_id == oid)
            .and_then(|extension| T::from_der(extension.extn_value.as_bytes()).ok())
    }

    fn alt_names(&self) -> Vec<GeneralName> {
        self.extension::<SubjectAltName>(SUBJECT_ALT_NAME)
            .map(|names| names.0)
            .unwrap_or_default()
    }

    fn is_ca(&self) -> bool {
        self.extension::<BasicConstraints>(BASIC_CONSTRAINTS)
            .is_some_and(|constraints| constraints.ca)
    }

    /// Whether `issuer` issued this certificate: it names `issuer`'s
    /// subject as its issuer, `issuer` is a CA, and `issuer`'s key signed
    /// it.
    pub(crate) fn issued_by(&self, issuer: &Parsed) -> bool {
        let tbs = &self.certificate.tbs_certificate;
        if tbs.issuer != issuer.certificate.tbs_certificate.subject || !issuer.is_ca() {
            return false;
        }
        let Some(key) = issuer
            .certificate
            .tbs_certificate
            .subject_public_key_info
            .to_der()
            .ok()
            .and_then(|der| Public::from_der(&der).ok())
        else {
            return false;
        };
        let Some(signature) = self.certificate.signature.as_bytes() else {
            return false;
        };
        key.verify_certificate_signature(
            self.certificate.signature_algorithm.oid,
            &self.signed,
            signature,
        )
    }
}

fn date_time(since_epoch: std::time::Duration) -> Value {
    Value::DateTime(since_epoch.as_nanos() as i128)
}

fn ip_text(bytes: &[u8]) -> Option<String> {
    match bytes.len() {
        4 => Some(std::net::Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?).to_string()),
        16 => Some(std::net::Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?).to_string()),
        _ => None,
    }
}

/// The serial number as hex, without the zero byte DER puts in front of a
/// number whose highest bit is set.
fn hex(bytes: &[u8]) -> String {
    let start = bytes
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(bytes.len().saturating_sub(1));
    bytes[start..].iter().map(|b| format!("{b:02x}")).collect()
}
