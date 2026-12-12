//! X.509 certificates (RFC 5280) in `std/crypto`: what a certificate says
//! as a `Certificate` value, and whether one issued another.

use std::sync::{Arc, OnceLock};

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

/// The Mozilla root CAs bundled by `webpki-root-certs` as a
/// `List<Certificate>`, read once per process.
pub(crate) fn system_roots() -> Value {
    static ROOTS: OnceLock<Value> = OnceLock::new();
    ROOTS
        .get_or_init(|| {
            Value::List(Arc::new(
                webpki_root_certs::TLS_SERVER_ROOT_CERTS
                    .iter()
                    .filter_map(|der| parse(der).ok())
                    .map(|root| root.to_value())
                    .collect(),
            ))
        })
        .clone()
}

/// Whether a chain runs from `leaf` through `intermediates` up to one of
/// `roots`, each certificate valid at `at` (nanoseconds since 1970) and
/// meant for a server, and `leaf` names `host` when one is given.
pub(crate) fn verify_chain(
    leaf: &Parsed,
    intermediates: &[Parsed],
    roots: &[Parsed],
    at: i128,
    host: Option<&str>,
) -> Result<(), String> {
    use rustls::CertificateError as Failure;
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

    let seconds = u64::try_from(at.div_euclid(1_000_000_000))
        .map_err(|_| "`at` lies before 1970, before any certificate".to_string())?;
    let name = host
        .map(|host| {
            ServerName::try_from(host)
                .map_err(|_| format!("`{host}` is no host name or IP address"))
        })
        .transpose()?;
    let mut store = rustls::RootCertStore::empty();
    for root in roots {
        store
            .add(CertificateDer::from(root.der.as_slice()))
            .map_err(|e| format!("a certificate of `roots` cannot be trusted: {e}"))?;
    }
    let leaf_der = CertificateDer::from(leaf.der.as_slice());
    let parsed = rustls::server::ParsedCertificate::try_from(&leaf_der)
        .map_err(|e| format!("the certificate cannot be checked: {e}"))?;
    let intermediates: Vec<CertificateDer> = intermediates
        .iter()
        .map(|certificate| CertificateDer::from(certificate.der.as_slice()))
        .collect();
    let algorithms = rustls::crypto::ring::default_provider()
        .signature_verification_algorithms
        .all;
    let failure = |error: rustls::Error| match error {
        rustls::Error::InvalidCertificate(failure) => match failure {
            Failure::UnknownIssuer => {
                "no chain leads from the certificate to one of `roots`".to_string()
            }
            Failure::Expired | Failure::ExpiredContext { .. } => {
                "a certificate of the chain has expired at `at`".to_string()
            }
            Failure::NotValidYet | Failure::NotValidYetContext { .. } => {
                "a certificate of the chain is not valid yet at `at`".to_string()
            }
            Failure::BadSignature => "a signature in the chain does not hold".to_string(),
            Failure::NotValidForName | Failure::NotValidForNameContext { .. } => format!(
                "the certificate is not valid for `{}`",
                host.unwrap_or_default()
            ),
            Failure::InvalidPurpose | Failure::InvalidPurposeContext { .. } => {
                "the certificate is not one for a server".to_string()
            }
            Failure::Other(other) if other.to_string().contains("CaUsedAsEndEntity") => {
                "`leaf` is a CA, not the certificate of a server".to_string()
            }
            other => format!(
                "the chain does not hold: {}",
                rustls::Error::InvalidCertificate(other)
            ),
        },
        other => format!("the chain does not hold: {other}"),
    };
    rustls::client::verify_server_cert_signed_by_trust_anchor(
        &parsed,
        &store,
        &intermediates,
        UnixTime::since_unix_epoch(std::time::Duration::from_secs(seconds)),
        algorithms,
    )
    .map_err(failure)?;
    if let Some(name) = name {
        rustls::client::verify_server_name(&parsed, &name).map_err(failure)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_root_reads_as_a_ca() {
        let Value::List(roots) = system_roots() else {
            panic!("`system_roots` is a list");
        };
        assert_eq!(
            roots.len(),
            webpki_root_certs::TLS_SERVER_ROOT_CERTS.len(),
            "a bundled root does not parse"
        );
    }
}
