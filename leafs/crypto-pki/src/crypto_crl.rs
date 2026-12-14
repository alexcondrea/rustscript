//! Certificate revocation lists (RFC 5280, section 5) in `std/crypto`:
//! what a CRL says as a `Crl` value, whether a CA issued it, and which
//! certificates of a chain it revokes.

use std::sync::Arc;

use crate::value::{StructVal, Value};
use der::Decode;
use spki::ObjectIdentifier;
use x509_cert::crl::CertificateList;
use x509_cert::ext::pkix::CrlNumber;

use crate::crypto_certificate::{Parsed, date_time, hex, signed_bytes, text};

const CRL_NUMBER: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.20");

/// A CRL read from its DER bytes, with the bytes it signs.
pub(crate) struct ParsedCrl {
    list: CertificateList,
    signed: Vec<u8>,
    der: Vec<u8>,
}

pub(crate) fn parse(der: &[u8]) -> Result<ParsedCrl, String> {
    let unreadable =
        |e: der::Error| format!("the bytes are no certificate revocation list in DER: {e}");
    let list = CertificateList::from_der(der).map_err(unreadable)?;
    let signed = signed_bytes(der).map_err(unreadable)?;
    Ok(ParsedCrl {
        list,
        signed,
        der: der.to_vec(),
    })
}

/// The CRL a `Crl` value holds in its `der` field.
pub(crate) fn of_value(value: &Value) -> Result<Result<ParsedCrl, String>, String> {
    let Value::Struct(crl) = value else {
        return Err(format!("expected a `Crl`, got {value}"));
    };
    match crl.fields.iter().find(|(name, _)| name == "der") {
        Some((_, Value::Bytes(der))) => Ok(parse(der)),
        _ => Err("a `Crl` has `der: Bytes`".to_string()),
    }
}

/// The CRLs of a `List<Crl>`; the inner `Err` names one whose `der` holds
/// none.
pub(crate) fn list_of(value: &Value) -> Result<Result<Vec<ParsedCrl>, String>, String> {
    let Value::List(items) = value else {
        return Err(format!("expected a `List<Crl>`, got {value}"));
    };
    let mut parsed = Vec::with_capacity(items.len());
    for item in items.iter() {
        match of_value(item)? {
            Ok(crl) => parsed.push(crl),
            Err(message) => return Ok(Err(message)),
        }
    }
    Ok(Ok(parsed))
}

impl ParsedCrl {
    pub(crate) fn to_value(&self) -> Value {
        let tbs = &self.list.tbs_cert_list;
        let number = tbs
            .crl_extensions
            .iter()
            .flatten()
            .find(|extension| extension.extn_id == CRL_NUMBER)
            .and_then(|extension| CrlNumber::from_der(extension.extn_value.as_bytes()).ok())
            .map(|number| Box::new(text(hex(number.0.as_bytes()))));
        let revoked = tbs
            .revoked_certificates
            .iter()
            .flatten()
            .map(|entry| {
                Value::Struct(Arc::new(StructVal {
                    name: "RevokedCertificate".to_string(),
                    fields: vec![
                        (
                            "serial".to_string(),
                            text(hex(entry.serial_number.as_bytes())),
                        ),
                        (
                            "revoked_at".to_string(),
                            date_time(entry.revocation_date.to_unix_duration()),
                        ),
                    ],
                }))
            })
            .collect();
        Value::Struct(Arc::new(StructVal {
            name: "Crl".to_string(),
            fields: vec![
                ("issuer".to_string(), text(tbs.issuer.to_string())),
                ("number".to_string(), Value::Option(number)),
                (
                    "this_update".to_string(),
                    date_time(tbs.this_update.to_unix_duration()),
                ),
                (
                    "next_update".to_string(),
                    Value::Option(
                        tbs.next_update
                            .map(|at| Box::new(date_time(at.to_unix_duration()))),
                    ),
                ),
                ("revoked".to_string(), Value::List(Arc::new(revoked))),
                ("der".to_string(), Value::Bytes(Arc::new(self.der.clone()))),
            ],
        }))
    }

    /// Whether `issuer` issued this CRL: the CRL names it as its issuer,
    /// `issuer` is a CA whose key usages, if it lists any, allow signing
    /// CRLs, and its key made the signature.
    pub(crate) fn issued_by(&self, issuer: &Parsed) -> bool {
        if self.list.tbs_cert_list.issuer != *issuer.subject()
            || !issuer.is_ca()
            || issuer.key_usage().is_some_and(|usage| !usage.crl_sign())
        {
            return false;
        }
        let (Some(key), Some(signature)) = (issuer.public_key(), self.list.signature.as_bytes())
        else {
            return false;
        };
        key.verify_certificate_signature(self.list.signature_algorithm.oid, &self.signed, signature)
    }

    /// Whether the CRL lists the serial number `serial` (hex, as
    /// `Certificate.serial`).
    fn revokes(&self, serial: &str) -> bool {
        self.list
            .tbs_cert_list
            .revoked_certificates
            .iter()
            .flatten()
            .any(|entry| hex(entry.serial_number.as_bytes()) == serial)
    }
}

/// `Err` when one of `crls` that the issuer of a certificate in the chain
/// from `leaf` signed revokes that certificate. It runs once
/// `verify_chain` has accepted the chain, which checked every signature,
/// so a certificate's issuers are the candidates that carry its issuer
/// name, up to one of `roots`.
pub(crate) fn check_revocation(
    leaf: &Parsed,
    intermediates: &[Parsed],
    roots: &[Parsed],
    crls: &[ParsedCrl],
) -> Result<(), String> {
    if crls.is_empty() {
        return Ok(());
    }
    let mut current = leaf;
    for _ in 0..=intermediates.len() {
        let from_roots = issuers_of(current, roots);
        let from_intermediates = issuers_of(current, intermediates);
        let serial = current.serial();
        for issuer in from_roots.iter().chain(&from_intermediates) {
            if crls
                .iter()
                .any(|crl| crl.revokes(&serial) && crl.issued_by(issuer))
            {
                return Err(format!(
                    "the certificate `{}` with serial `{serial}` is revoked by a CRL of `{}`",
                    current.subject(),
                    issuer.subject()
                ));
            }
        }
        match (from_roots.is_empty(), from_intermediates.first()) {
            (true, Some(next)) => current = next,
            _ => return Ok(()),
        }
    }
    Ok(())
}

/// The candidates that carry `certificate`'s issuer name, other than
/// `certificate` itself.
fn issuers_of<'a>(certificate: &Parsed, candidates: &'a [Parsed]) -> Vec<&'a Parsed> {
    candidates
        .iter()
        .filter(|candidate| {
            candidate.subject() == certificate.issuer() && candidate.der() != certificate.der()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_hold_no_crl_do_not_parse() {
        assert!(parse(b"no crl").is_err());
    }
}
