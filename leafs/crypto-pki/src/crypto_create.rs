//! Making X.509 certificates (RFC 5280) and certificate signing requests
//! (RFC 2986) in `std/crypto`. `rcgen` writes the structures; the keys of
//! `crypto_keys` sign them, all deterministically (Ed25519, ECDSA with the
//! RFC 6979 nonce, RSA PKCS #1 v1.5), so the same input gives the same
//! bytes and the functions need no capability.

use std::str::FromStr;
use std::sync::Arc;

use crate::value::{StructVal, Value};
use der::asn1::ObjectIdentifier;
use der::{Decode, Encode, Tag, Tagged};
use rcgen::string::{BmpString, Ia5String, PrintableString, TeletexString, UniversalString};
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, DnValue,
    ExtendedKeyUsagePurpose, IsCa, Issuer, KeyIdMethod, KeyUsagePurpose, PublicKeyData, SanType,
    SerialNumber, SignatureAlgorithm, SigningKey,
};
use sha2::Digest;
use x509_cert::attr::AttributeTypeAndValue;
use x509_cert::ext::pkix::SubjectAltName;
use x509_cert::name::Name;

use crate::crypto_certificate::{self, AltNames, Parsed, signed_bytes, text, texts};
use crate::crypto_keys::{Private, Public, RsaOptions, private_of, public_of, public_value};

const SUBJECT_ALT_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.17");
/// The universal tag of `UniversalString`, which `der` has no name for.
const UNIVERSAL_STRING: u8 = 0x1c;
const EXTENSION_REQUEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.14");

/// A public key as `rcgen` writes it into a certificate.
struct SubjectKey {
    bits: Vec<u8>,
    algorithm: &'static SignatureAlgorithm,
}

impl SubjectKey {
    fn of(key: &Public) -> Result<SubjectKey, String> {
        let algorithm = match key {
            Public::Ed25519(_) => &rcgen::PKCS_ED25519,
            Public::P256(_) => &rcgen::PKCS_ECDSA_P256_SHA256,
            Public::P384(_) => &rcgen::PKCS_ECDSA_P384_SHA384,
            Public::Rsa(_) => &rcgen::PKCS_RSA_SHA256,
            Public::X25519(_) => {
                return Err(
                    "an X25519 key cannot sign, so it cannot be the key of a certificate or a request; use Ed25519, P256, P384 or Rsa"
                        .to_string(),
                );
            }
        };
        let der = key.to_der();
        let info = spki::SubjectPublicKeyInfoRef::from_der(&der)
            .map_err(|e| format!("the public key does not encode: {e}"))?;
        Ok(SubjectKey {
            bits: info.subject_public_key.raw_bytes().to_vec(),
            algorithm,
        })
    }
}

impl PublicKeyData for SubjectKey {
    fn der_bytes(&self) -> &[u8] {
        &self.bits
    }

    fn algorithm(&self) -> &'static SignatureAlgorithm {
        self.algorithm
    }
}

/// A private key that signs as certificates carry signatures: Ed25519,
/// ECDSA in ASN.1 with the curve's own hash, RSA PKCS #1 v1.5 with SHA-256.
struct Signer {
    key: Private,
    public: SubjectKey,
}

impl Signer {
    fn of(key: Private) -> Result<Signer, String> {
        let public = SubjectKey::of(&key.public())?;
        Ok(Signer { key, public })
    }
}

impl PublicKeyData for Signer {
    fn der_bytes(&self) -> &[u8] {
        &self.public.bits
    }

    fn algorithm(&self) -> &'static SignatureAlgorithm {
        self.public.algorithm
    }
}

impl SigningKey for Signer {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        use p256::ecdsa::signature::Signer as _;
        match &self.key {
            Private::P256(key) => {
                let signature: p256::ecdsa::Signature =
                    p256::ecdsa::SigningKey::from(key).sign(message);
                Ok(signature.to_der().as_bytes().to_vec())
            }
            Private::P384(key) => {
                let signature: p384::ecdsa::Signature =
                    p384::ecdsa::SigningKey::from(key).sign(message);
                Ok(signature.to_der().as_bytes().to_vec())
            }
            key => key
                .sign(
                    message,
                    RsaOptions {
                        hash: "Sha256",
                        pss: false,
                    },
                )
                .map_err(|_| rcgen::Error::RemoteKeyError),
        }
    }
}

/// The fields of a struct value by name.
struct Fields<'a> {
    ty: &'a str,
    fields: &'a [(String, Value)],
}

impl<'a> Fields<'a> {
    fn of(value: &'a Value, ty: &'a str) -> Result<Fields<'a>, String> {
        match value {
            Value::Struct(record) => Ok(Fields {
                ty,
                fields: &record.fields,
            }),
            other => Err(format!("expected a `{ty}`, got {other}")),
        }
    }

    fn get(&self, name: &str) -> Result<&'a Value, String> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
            .ok_or_else(|| format!("a `{}` has the field `{name}`", self.ty))
    }

    fn string(&self, name: &str) -> Result<&'a str, String> {
        match self.get(name)? {
            Value::String(text) => Ok(text.as_str()),
            other => Err(format!("`{}.{name}` is a `String`, got {other}", self.ty)),
        }
    }

    fn date_time(&self, name: &str) -> Result<i128, String> {
        match self.get(name)? {
            Value::DateTime(at) => Ok(*at),
            other => Err(format!("`{}.{name}` is a `DateTime`, got {other}", self.ty)),
        }
    }

    fn bool(&self, name: &str) -> Result<bool, String> {
        match self.get(name)? {
            Value::Bool(flag) => Ok(*flag),
            other => Err(format!("`{}.{name}` is a `Bool`, got {other}", self.ty)),
        }
    }

    fn list(&self, name: &str) -> Result<&'a [Value], String> {
        match self.get(name)? {
            Value::List(items) => Ok(items.as_slice()),
            other => Err(format!("`{}.{name}` is a `List`, got {other}", self.ty)),
        }
    }
}

fn strings<'a>(items: &'a [Value], what: &str) -> Result<Vec<&'a str>, String> {
    items
        .iter()
        .map(|item| match item {
            Value::String(text) => Ok(text.as_str()),
            other => Err(format!("`{what}` holds `String`s, got {other}")),
        })
        .collect()
}

fn variants<'a>(items: &'a [Value], what: &str) -> Result<Vec<&'a str>, String> {
    items
        .iter()
        .map(|item| match item {
            Value::Enum(variant) => Ok(variant.variant.as_str()),
            other => Err(format!("`{what}` holds enum variants, got {other}")),
        })
        .collect()
}

/// The alternative names of a new certificate or request; `Err` names one
/// that is not what its list holds.
fn alt_names(
    dns_names: &[&str],
    email_addresses: &[&str],
    ip_addresses: &[&str],
    uris: &[&str],
) -> Result<Vec<SanType>, String> {
    let ia5 = |name: &str, what: &str| {
        Ia5String::try_from(name)
            .map_err(|_| format!("`{name}` is no {what}: it holds a character beyond ASCII"))
    };
    let mut names = Vec::new();
    for name in dns_names {
        if name.is_empty() {
            return Err("a DNS name is not empty".to_string());
        }
        names.push(SanType::DnsName(ia5(name, "DNS name")?));
    }
    for address in email_addresses {
        if !address.contains('@') {
            return Err(format!("`{address}` is no email address"));
        }
        names.push(SanType::Rfc822Name(ia5(address, "email address")?));
    }
    for ip in ip_addresses {
        let parsed = std::net::IpAddr::from_str(ip)
            .map_err(|_| format!("`{ip}` is no IPv4 or IPv6 address"))?;
        names.push(SanType::IpAddress(parsed));
    }
    for uri in uris {
        if !uri.contains(':') {
            return Err(format!("`{uri}` is no URI: it has no scheme"));
        }
        names.push(SanType::URI(ia5(uri, "URI")?));
    }
    Ok(names)
}

/// A distinguished name as `rcgen` writes it, with the same attributes in
/// the same order and string types, so the bytes match where an issuer's
/// subject must reappear as the issuer of what it signs.
fn distinguished_name(name: &Name) -> Result<DistinguishedName, String> {
    let mut written = DistinguishedName::new();
    for part in name.0.iter() {
        let mut attributes = part.0.iter();
        let (Some(attribute), None) = (attributes.next(), attributes.next()) else {
            return Err(format!(
                "the name `{name}` has a part with several attributes joined by `+`, which a new certificate cannot write"
            ));
        };
        let ty = DnType::from_oid(&attribute.oid.arcs().map(u64::from).collect::<Vec<_>>());
        if written.get(&ty).is_some() {
            return Err(format!(
                "the name `{name}` holds the attribute {} twice, which a new certificate cannot write",
                attribute.oid
            ));
        }
        written.push(ty, attribute_value(name, attribute)?);
    }
    Ok(written)
}

fn attribute_value(name: &Name, attribute: &AttributeTypeAndValue) -> Result<DnValue, String> {
    let bytes = attribute.value.value();
    let unreadable = || format!("the name `{name}` holds a value that does not read");
    let utf8 = || std::str::from_utf8(bytes).map_err(|_| unreadable());
    Ok(match attribute.value.tag() {
        Tag::Utf8String => DnValue::Utf8String(utf8()?.to_string()),
        Tag::PrintableString => {
            DnValue::PrintableString(PrintableString::try_from(utf8()?).map_err(|_| unreadable())?)
        }
        Tag::Ia5String => {
            DnValue::Ia5String(Ia5String::try_from(utf8()?).map_err(|_| unreadable())?)
        }
        Tag::TeletexString => {
            DnValue::TeletexString(TeletexString::try_from(utf8()?).map_err(|_| unreadable())?)
        }
        Tag::BmpString => {
            DnValue::BmpString(BmpString::from_utf16be(bytes.to_vec()).map_err(|_| unreadable())?)
        }
        tag if tag.octet() == UNIVERSAL_STRING => DnValue::UniversalString(
            UniversalString::from_utf32be(bytes.to_vec()).map_err(|_| unreadable())?,
        ),
        other => {
            return Err(format!(
                "the name `{name}` holds a value of the ASN.1 type {other}, which a new certificate cannot write"
            ));
        }
    })
}

/// The distinguished name written as text (RFC 4514, `CN=example.com,O=Example`).
fn subject_name(subject: &str) -> Result<DistinguishedName, String> {
    if subject.is_empty() {
        return Ok(DistinguishedName::new());
    }
    let name = Name::from_str(subject).map_err(|_| {
        format!("`{subject}` is no distinguished name; write it as `CN=example.com,O=Example`")
    })?;
    distinguished_name(&name)
}

fn date(at: i128, what: &str) -> Result<time::OffsetDateTime, String> {
    time::OffsetDateTime::from_unix_timestamp_nanos(at)
        .ok()
        .filter(|date| (0..=9999).contains(&date.year()))
        .ok_or_else(|| format!("`{what}` lies outside the years 0 to 9999 a certificate can hold"))
}

/// The serial number given in hex: 1 to 20 bytes, not zero.
fn serial(hex: &str, what: &str) -> Result<SerialNumber, String> {
    let digits = hex.strip_prefix("0x").unwrap_or(hex);
    let padded = if digits.len() % 2 == 1 {
        format!("0{digits}")
    } else {
        digits.to_string()
    };
    let bytes = (0..padded.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(padded.get(at..at + 2).unwrap_or("zz"), 16))
        .collect::<Result<Vec<u8>, _>>()
        .map_err(|_| format!("`{what}` is a number in hex, as `01ab`; found `{hex}`"))?;
    let start = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    let bytes = &bytes[start..];
    if bytes.is_empty() {
        return Err(format!("`{what}` is a positive number; found `{hex}`"));
    }
    if bytes.len() > 20 {
        return Err(format!(
            "`{what}` has at most 20 bytes (40 hex digits); found {}",
            bytes.len()
        ));
    }
    Ok(SerialNumber::from_slice(bytes))
}

fn key_usage(variant: &str) -> Result<KeyUsagePurpose, String> {
    Ok(match variant {
        "DigitalSignature" => KeyUsagePurpose::DigitalSignature,
        "ContentCommitment" => KeyUsagePurpose::ContentCommitment,
        "KeyEncipherment" => KeyUsagePurpose::KeyEncipherment,
        "DataEncipherment" => KeyUsagePurpose::DataEncipherment,
        "KeyAgreement" => KeyUsagePurpose::KeyAgreement,
        "CertSign" => KeyUsagePurpose::KeyCertSign,
        "CrlSign" => KeyUsagePurpose::CrlSign,
        other => return Err(format!("`KeyUsage` has no variant `{other}`")),
    })
}

fn extended_key_usage(variant: &str) -> Result<ExtendedKeyUsagePurpose, String> {
    Ok(match variant {
        "ServerAuth" => ExtendedKeyUsagePurpose::ServerAuth,
        "ClientAuth" => ExtendedKeyUsagePurpose::ClientAuth,
        "CodeSigning" => ExtendedKeyUsagePurpose::CodeSigning,
        "EmailProtection" => ExtendedKeyUsagePurpose::EmailProtection,
        "TimeStamping" => ExtendedKeyUsagePurpose::TimeStamping,
        "OcspSigning" => ExtendedKeyUsagePurpose::OcspSigning,
        other => return Err(format!("`ExtendedKeyUsage` has no variant `{other}`")),
    })
}

/// The key usages a certificate's extension allows, as `rcgen` names them.
fn key_usages_of(certificate: &Parsed) -> Vec<KeyUsagePurpose> {
    let Some(usage) = certificate.key_usage() else {
        return Vec::new();
    };
    [
        (usage.digital_signature(), KeyUsagePurpose::DigitalSignature),
        (usage.non_repudiation(), KeyUsagePurpose::ContentCommitment),
        (usage.key_encipherment(), KeyUsagePurpose::KeyEncipherment),
        (usage.data_encipherment(), KeyUsagePurpose::DataEncipherment),
        (usage.key_agreement(), KeyUsagePurpose::KeyAgreement),
        (usage.key_cert_sign(), KeyUsagePurpose::KeyCertSign),
        (usage.crl_sign(), KeyUsagePurpose::CrlSign),
        (usage.encipher_only(), KeyUsagePurpose::EncipherOnly),
        (usage.decipher_only(), KeyUsagePurpose::DecipherOnly),
    ]
    .into_iter()
    .filter_map(|(set, purpose)| set.then_some(purpose))
    .collect()
}

/// The key identifier of a public key: the first 20 bytes of the SHA-256
/// of its SubjectPublicKeyInfo (RFC 7093, method 1).
fn key_identifier(key: &Public) -> Vec<u8> {
    sha2::Sha256::digest(key.to_der())[..20].to_vec()
}

/// The issuer `rcgen` signs with: the certificate's subject, key
/// identifier and key usages, and `signer`, which must be its private key.
fn issuer<'a>(
    certificate: &Parsed,
    signer: Signer,
    what: &str,
) -> Result<Issuer<'a, Signer>, String> {
    let Some(key) = certificate.public_key() else {
        return Err(format!(
            "`{what}` holds a key of a kind this module does not know"
        ));
    };
    if key.to_der() != signer.key.public().to_der() {
        return Err(format!("`signer` is not the private key of `{what}`"));
    }
    let mut params = CertificateParams::default();
    params.distinguished_name = distinguished_name(certificate.subject())?;
    params.key_identifier_method = KeyIdMethod::PreSpecified(
        certificate
            .subject_key_identifier()
            .unwrap_or_else(|| key_identifier(&key)),
    );
    params.key_usages = key_usages_of(certificate);
    Ok(Issuer::new(params, signer))
}

/// The certificate `template` describes for `key`, signed by `signer`:
/// with `issuer`'s name when one is given, else by itself, `signer` then
/// the private half of `key`.
pub(crate) fn create_certificate(
    template: &Value,
    key: &Value,
    signer: &Value,
    issuer: Option<&Value>,
) -> Result<Result<Value, String>, String> {
    let fields = Fields::of(template, "CertificateTemplate")?;
    let subject = fields.string("subject")?;
    let serial_hex = fields.string("serial")?;
    let not_before = fields.date_time("not_before")?;
    let not_after = fields.date_time("not_after")?;
    let dns_names = strings(fields.list("dns_names")?, "dns_names")?;
    let email_addresses = strings(fields.list("email_addresses")?, "email_addresses")?;
    let ip_addresses = strings(fields.list("ip_addresses")?, "ip_addresses")?;
    let uris = strings(fields.list("uris")?, "uris")?;
    let is_ca = fields.bool("is_ca")?;
    let key_usages = variants(fields.list("key_usages")?, "key_usages")?;
    let extended_key_usages = variants(fields.list("extended_key_usages")?, "extended_key_usages")?;
    let key = public_of(key)?;
    let signer = private_of(signer)?;
    let issuer = issuer.map(crypto_certificate::of_value).transpose()?;
    Ok((|| {
        let key = key?;
        let subject_key = SubjectKey::of(&key)?;
        let signer = Signer::of(signer?)?;
        if not_after < not_before {
            return Err("`not_after` lies before `not_before`".to_string());
        }
        let mut params = CertificateParams::default();
        params.not_before = date(not_before, "not_before")?;
        params.not_after = date(not_after, "not_after")?;
        params.serial_number = Some(serial(serial_hex, "serial")?);
        params.subject_alt_names = alt_names(&dns_names, &email_addresses, &ip_addresses, &uris)?;
        params.distinguished_name = subject_name(subject)?;
        params.is_ca = if is_ca {
            IsCa::Ca(BasicConstraints::Unconstrained)
        } else {
            IsCa::ExplicitNoCa
        };
        params.key_usages = key_usages
            .iter()
            .map(|variant| key_usage(variant))
            .collect::<Result<_, _>>()?;
        params.extended_key_usages = extended_key_usages
            .iter()
            .map(|variant| extended_key_usage(variant))
            .collect::<Result<_, _>>()?;
        params.key_identifier_method = KeyIdMethod::PreSpecified(key_identifier(&key));
        let created = match issuer {
            None => {
                if signer.key.public().to_der() != key.to_der() {
                    return Err(
                        "`signer` is not the private half of `key`; a certificate without `issuer` signs itself"
                            .to_string(),
                    );
                }
                params.self_signed(&signer)
            }
            Some(issuer) => {
                let issuer = issuer?;
                if !issuer.is_ca() {
                    return Err("`issuer` is no CA and cannot issue certificates".to_string());
                }
                let issuer = self::issuer(&issuer, signer, "issuer")?;
                params.use_authority_key_identifier_extension = true;
                params.signed_by(&subject_key, &issuer)
            }
        }
        .map_err(|e| format!("the certificate cannot be made: {e}"))?;
        Ok(crypto_certificate::parse(created.der())?.to_value())
    })())
}

/// A certificate signing request for `subject` and the alternative names,
/// signed by `key`.
pub(crate) fn create_csr(
    subject: &str,
    key: &Value,
    names: [&[Value]; 4],
) -> Result<Result<Value, String>, String> {
    let [dns_names, ip_addresses, email_addresses, uris] = names;
    let dns_names = strings(dns_names, "dns_names")?;
    let ip_addresses = strings(ip_addresses, "ip_addresses")?;
    let email_addresses = strings(email_addresses, "email_addresses")?;
    let uris = strings(uris, "uris")?;
    let key = private_of(key)?;
    Ok((|| {
        let signer = Signer::of(key?)?;
        let mut params = CertificateParams::default();
        params.subject_alt_names = alt_names(&dns_names, &email_addresses, &ip_addresses, &uris)?;
        params.distinguished_name = subject_name(subject)?;
        let request = params
            .serialize_request(&signer)
            .map_err(|e| format!("the request cannot be made: {e}"))?;
        parse_csr(request.der())
    })())
}

/// What a certificate signing request says, once its signature holds.
pub(crate) fn parse_csr(der: &[u8]) -> Result<Value, String> {
    let unreadable =
        |e: der::Error| format!("the bytes are no certificate signing request in DER: {e}");
    let request = x509_cert::request::CertReq::from_der(der).map_err(unreadable)?;
    let signed = signed_bytes(der).map_err(unreadable)?;
    let info = &request.info;
    let key = info
        .public_key
        .to_der()
        .ok()
        .and_then(|der| Public::from_der(&der).ok());
    let holds = match (&key, request.signature.as_bytes()) {
        (Some(key), Some(signature)) => {
            key.verify_certificate_signature(request.algorithm.oid, &signed, signature)
        }
        _ => false,
    };
    if !holds {
        return Err(
            "the request's signature does not hold for its own key (or the key is of a kind this module does not know)"
                .to_string(),
        );
    }
    let mut names = Vec::new();
    for attribute in info.attributes.iter() {
        if attribute.oid != EXTENSION_REQUEST {
            continue;
        }
        for value in attribute.values.iter() {
            let extensions: x509_cert::ext::Extensions = value
                .decode_as()
                .map_err(|e| format!("the request's extensions do not read: {e}"))?;
            for extension in extensions {
                if extension.extn_id == SUBJECT_ALT_NAME {
                    let alt = SubjectAltName::from_der(extension.extn_value.as_bytes())
                        .map_err(|e| format!("the request's alternative names do not read: {e}"))?;
                    names.extend(alt.0);
                }
            }
        }
    }
    let AltNames {
        dns_names,
        email_addresses,
        ip_addresses,
        uris,
    } = AltNames::of(names);
    Ok(Value::Struct(Arc::new(StructVal {
        name: "CertificateRequest".to_string(),
        fields: vec![
            ("subject".to_string(), text(info.subject.to_string())),
            ("dns_names".to_string(), texts(dns_names)),
            ("email_addresses".to_string(), texts(email_addresses)),
            ("ip_addresses".to_string(), texts(ip_addresses)),
            ("uris".to_string(), texts(uris)),
            (
                "public_key".to_string(),
                Value::Option(key.map(|key| Box::new(public_value(&key)))),
            ),
            ("der".to_string(), Value::Bytes(Arc::new(der.to_vec()))),
        ],
    })))
}

/// A CRL listing `revoked` (`RevokedCertificate` values), signed by
/// `signer`, the private key of the CA `issuer`.
pub(crate) fn create_crl(
    revoked: &[Value],
    number: &str,
    this_update: i128,
    next_update: i128,
    signer: &Value,
    issuer: &Value,
) -> Result<Result<Value, String>, String> {
    let mut entries = Vec::with_capacity(revoked.len());
    for entry in revoked {
        let fields = Fields::of(entry, "RevokedCertificate")?;
        entries.push((fields.string("serial")?, fields.date_time("revoked_at")?));
    }
    let signer = private_of(signer)?;
    let issuer = crypto_certificate::of_value(issuer)?;
    Ok((|| {
        let issuer = issuer?;
        if !issuer.is_ca() {
            return Err("`issuer` is no CA and cannot issue a CRL".to_string());
        }
        if issuer.key_usage().is_some_and(|usage| !usage.crl_sign()) {
            return Err(
                "`issuer` lists key usages without `CrlSign`, so it cannot issue a CRL".to_string(),
            );
        }
        if next_update <= this_update {
            return Err("`next_update` lies before or at `this_update`".to_string());
        }
        let revoked_certs = entries
            .iter()
            .map(|(serial_hex, revoked_at)| {
                Ok(rcgen::RevokedCertParams {
                    serial_number: serial(serial_hex, "serial")?,
                    revocation_time: date(*revoked_at, "revoked_at")?,
                    reason_code: None,
                    invalidity_date: None,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let key_identifier_method = KeyIdMethod::PreSpecified(
            issuer
                .subject_key_identifier()
                .or_else(|| issuer.public_key().map(|key| key_identifier(&key)))
                .unwrap_or_default(),
        );
        let params = rcgen::CertificateRevocationListParams {
            this_update: date(this_update, "this_update")?,
            next_update: date(next_update, "next_update")?,
            crl_number: serial(number, "number")?,
            issuing_distribution_point: None,
            revoked_certs,
            key_identifier_method,
        };
        let issuer = self::issuer(&issuer, Signer::of(signer?)?, "issuer")?;
        let crl = params
            .signed_by(&issuer)
            .map_err(|e| format!("the CRL cannot be made: {e}"))?;
        Ok(crate::crypto_crl::parse(crl.der())?.to_value())
    })())
}
