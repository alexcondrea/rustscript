//! The public-key part of `std/crypto`: keys as values that hold their DER
//! bytes (PKCS#8 for a private key, SubjectPublicKeyInfo for a public one),
//! signatures, and key agreement.
//!
//! A key is read again from its bytes on every call, so a `PrivateKey` or
//! `PublicKey` a program builds or stores is checked the same way as one
//! this module made.

use std::sync::Arc;

use crate::value::{EnumData, EnumVal, StructVal, Value};
use der::Decode;
use der::asn1::OctetStringRef;
use p256::ecdsa::signature::{Signer, Verifier};
use pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey};
use rand::RngCore;
use rsa::pkcs1::{DecodeRsaPrivateKey, DecodeRsaPublicKey};
use rsa::traits::PublicKeyParts;
use spki::ObjectIdentifier;

const ED25519: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.112");
const X25519: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.110");
const EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");

/// PKCS#8 of an Ed25519 or X25519 key (RFC 8410) up to its 32 bytes; the
/// byte at `OID_LAST` names the curve.
const PKCS8_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];
/// SubjectPublicKeyInfo of an Ed25519 or X25519 key up to its 32 bytes.
const SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];
/// Where the last byte of the curve's OID is in both prefixes.
const PKCS8_OID_LAST: usize = 11;
const SPKI_OID_LAST: usize = 8;

pub(crate) enum Private {
    Ed25519(ed25519_dalek::SigningKey),
    X25519(x25519_dalek::StaticSecret),
    P256(p256::SecretKey),
    P384(p384::SecretKey),
    Rsa(rsa::RsaPrivateKey),
}

pub(crate) enum Public {
    Ed25519(ed25519_dalek::VerifyingKey),
    X25519(x25519_dalek::PublicKey),
    P256(p256::PublicKey),
    P384(p384::PublicKey),
    Rsa(rsa::RsaPublicKey),
}

/// How RSA signs and encrypts: the hash, and for signatures the padding.
#[derive(Clone, Copy)]
pub(crate) struct RsaOptions<'a> {
    pub(crate) hash: &'a str,
    pub(crate) pss: bool,
}

/// Calls `$body` with `$d` bound to the SHA-1 or SHA-2 type `$hash` names.
macro_rules! with_rsa_digest {
    ($hash:expr, $d:ident => $body:expr) => {
        match $hash {
            "Sha1" => {
                type $d = sha1::Sha1;
                Ok($body)
            }
            "Sha224" => {
                type $d = sha2::Sha224;
                Ok($body)
            }
            "Sha256" => {
                type $d = sha2::Sha256;
                Ok($body)
            }
            "Sha384" => {
                type $d = sha2::Sha384;
                Ok($body)
            }
            "Sha512" => {
                type $d = sha2::Sha512;
                Ok($body)
            }
            other => Err(format!(
                "RSA works with SHA-1 and SHA-2 (`Hash::Sha1` to `Hash::Sha512`), found `Hash::{other}`"
            )),
        }
    };
}

impl Private {
    fn kind(&self) -> &'static str {
        match self {
            Private::Ed25519(_) => "Ed25519",
            Private::X25519(_) => "X25519",
            Private::P256(_) => "P256",
            Private::P384(_) => "P384",
            Private::Rsa(_) => "Rsa",
        }
    }

    /// A key of `kind` from the system's secure generator.
    pub(crate) fn generate(kind: &str, bits: usize) -> Result<Private, String> {
        let mut seed = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut seed);
        Ok(match kind {
            "Ed25519" => Private::Ed25519(ed25519_dalek::SigningKey::from_bytes(&seed)),
            "X25519" => Private::X25519(x25519_dalek::StaticSecret::from(seed)),
            "P256" => Private::P256(p256::SecretKey::random(&mut rand::rngs::OsRng)),
            "P384" => Private::P384(p384::SecretKey::random(&mut rand::rngs::OsRng)),
            "Rsa" => Private::Rsa(
                rsa::RsaPrivateKey::new(&mut rand::rngs::OsRng, bits)
                    .map_err(|e| format!("no RSA key of {bits} bits: {e}"))?,
            ),
            other => return Err(format!("`KeyKind` has no variant `{other}`")),
        })
    }

    /// The key in PKCS#8 bytes (RFC 5208), its bytes in PKCS#8, a SEC1
    /// `EC PRIVATE KEY` or (for RSA) a PKCS#1 `RSA PRIVATE KEY`.
    pub(crate) fn from_der(der: &[u8]) -> Result<Private, String> {
        if let Ok(info) = pkcs8::PrivateKeyInfo::from_der(der) {
            let oid = info.algorithm.oid;
            if oid == ED25519 || oid == X25519 {
                let seed: [u8; 32] = OctetStringRef::from_der(info.private_key)
                    .ok()
                    .and_then(|inner| inner.as_bytes().try_into().ok())
                    .ok_or_else(|| "the private key does not hold 32 bytes".to_string())?;
                return Ok(if oid == ED25519 {
                    Private::Ed25519(ed25519_dalek::SigningKey::from_bytes(&seed))
                } else {
                    Private::X25519(x25519_dalek::StaticSecret::from(seed))
                });
            }
            if oid == EC_PUBLIC_KEY {
                if let Ok(key) = p256::SecretKey::from_pkcs8_der(der) {
                    return Ok(Private::P256(key));
                }
                if let Ok(key) = p384::SecretKey::from_pkcs8_der(der) {
                    return Ok(Private::P384(key));
                }
                return Err("the EC private key is on a curve other than P-256 and P-384".into());
            }
            if oid == RSA {
                return rsa::RsaPrivateKey::from_pkcs8_der(der)
                    .map(Private::Rsa)
                    .map_err(|e| format!("the RSA private key does not read: {e}"));
            }
            return Err(format!(
                "the private key is of an algorithm this module does not know ({oid})"
            ));
        }
        if let Ok(key) = p256::SecretKey::from_sec1_der(der) {
            return Ok(Private::P256(key));
        }
        if let Ok(key) = p384::SecretKey::from_sec1_der(der) {
            return Ok(Private::P384(key));
        }
        if let Ok(key) = rsa::RsaPrivateKey::from_pkcs1_der(der) {
            return Ok(Private::Rsa(key));
        }
        Err("the bytes are no private key in PKCS#8, SEC1 or PKCS#1 DER".into())
    }

    pub(crate) fn to_der(&self) -> Vec<u8> {
        match self {
            Private::Ed25519(key) => {
                curve25519_der(&PKCS8_PREFIX, PKCS8_OID_LAST, 0x70, &key.to_bytes())
            }
            Private::X25519(key) => {
                curve25519_der(&PKCS8_PREFIX, PKCS8_OID_LAST, 0x6e, key.as_bytes())
            }
            Private::P256(key) => key
                .to_pkcs8_der()
                .expect("a P-256 key encodes")
                .as_bytes()
                .to_vec(),
            Private::P384(key) => key
                .to_pkcs8_der()
                .expect("a P-384 key encodes")
                .as_bytes()
                .to_vec(),
            Private::Rsa(key) => key
                .to_pkcs8_der()
                .expect("an RSA key encodes")
                .as_bytes()
                .to_vec(),
        }
    }

    pub(crate) fn public(&self) -> Public {
        match self {
            Private::Ed25519(key) => Public::Ed25519(key.verifying_key()),
            Private::X25519(key) => Public::X25519(x25519_dalek::PublicKey::from(key)),
            Private::P256(key) => Public::P256(key.public_key()),
            Private::P384(key) => Public::P384(key.public_key()),
            Private::Rsa(key) => Public::Rsa(key.to_public_key()),
        }
    }

    /// The signature of `message`: Ed25519 (RFC 8032), and ECDSA with the
    /// curve's own hash (SHA-256 on P-256, SHA-384 on P-384) and nonce
    /// (RFC 6979) as `r` and `s` side by side, 64 or 96 bytes.
    pub(crate) fn sign(&self, message: &[u8], options: RsaOptions<'_>) -> Result<Vec<u8>, String> {
        match self {
            Private::Ed25519(key) => Ok(key.sign(message).to_bytes().to_vec()),
            Private::P256(key) => {
                let signature: p256::ecdsa::Signature =
                    p256::ecdsa::SigningKey::from(key).sign(message);
                Ok(signature.to_bytes().to_vec())
            }
            Private::P384(key) => {
                let signature: p384::ecdsa::Signature =
                    p384::ecdsa::SigningKey::from(key).sign(message);
                Ok(signature.to_bytes().to_vec())
            }
            Private::Rsa(key) => {
                let mut rng = rand::rngs::OsRng;
                with_rsa_digest!(options.hash, D => {
                    let hashed = <D as sha2::Digest>::digest(message);
                    if options.pss {
                        key.sign_with_rng(&mut rng, rsa::Pss::new::<D>(), &hashed)
                    } else {
                        key.sign_with_rng(&mut rng, rsa::Pkcs1v15Sign::new::<D>(), &hashed)
                    }
                    .map_err(|e| format!("RSA did not sign: {e}"))
                })?
            }
            Private::X25519(_) => {
                Err("an X25519 key agrees on secrets and cannot sign; sign with Ed25519".into())
            }
        }
    }

    /// The plaintext of RSA-OAEP `ciphertext`; the private key is blinded
    /// with fresh randomness, so the time it takes tells nothing about it.
    pub(crate) fn decrypt(&self, ciphertext: &[u8], hash: &str) -> Result<Vec<u8>, String> {
        let Private::Rsa(key) = self else {
            return Err(format!(
                "only an RSA key decrypts, found a key of kind {}; seal with a shared secret instead",
                self.kind()
            ));
        };
        with_rsa_digest!(hash, D => key
            .decrypt_blinded(&mut rand::rngs::OsRng, rsa::Oaep::new::<D>(), ciphertext)
            .map_err(|_| "the bytes were not encrypted for this key with this hash".to_string()))?
    }

    /// The secret this key and `peer` agree on (ECDH): the 32 bytes of
    /// X25519, the x-coordinate on P-256 and P-384.
    pub(crate) fn shared_secret(&self, peer: &Public) -> Result<Vec<u8>, String> {
        match (self, peer) {
            (Private::X25519(key), Public::X25519(peer)) => {
                let shared = key.diffie_hellman(peer);
                if !shared.was_contributory() {
                    return Err("the peer's X25519 key is a point of small order".into());
                }
                Ok(shared.as_bytes().to_vec())
            }
            (Private::P256(key), Public::P256(peer)) => Ok(p256::ecdh::diffie_hellman(
                key.to_nonzero_scalar(),
                peer.as_affine(),
            )
            .raw_secret_bytes()
            .to_vec()),
            (Private::P384(key), Public::P384(peer)) => Ok(p384::ecdh::diffie_hellman(
                key.to_nonzero_scalar(),
                peer.as_affine(),
            )
            .raw_secret_bytes()
            .to_vec()),
            (Private::Ed25519(_), _) => {
                Err("an Ed25519 key signs and cannot agree on secrets; use X25519".into())
            }
            (key, peer) => Err(format!(
                "keys of kind {} agree only with each other, found a key of kind {}",
                key.kind(),
                peer.kind()
            )),
        }
    }
}

impl Public {
    fn kind(&self) -> &'static str {
        match self {
            Public::Ed25519(_) => "Ed25519",
            Public::X25519(_) => "X25519",
            Public::P256(_) => "P256",
            Public::P384(_) => "P384",
            Public::Rsa(_) => "Rsa",
        }
    }

    /// The key in SubjectPublicKeyInfo DER (RFC 5280).
    pub(crate) fn from_der(der: &[u8]) -> Result<Public, String> {
        let Ok(info) = spki::SubjectPublicKeyInfoRef::from_der(der) else {
            return rsa::RsaPublicKey::from_pkcs1_der(der)
                .map(Public::Rsa)
                .map_err(|_| {
                    "the bytes are no public key in SubjectPublicKeyInfo or PKCS#1 DER".to_string()
                });
        };
        let oid = info.algorithm.oid;
        if oid == ED25519 || oid == X25519 {
            let raw: [u8; 32] = info
                .subject_public_key
                .as_bytes()
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or_else(|| "the public key does not hold 32 bytes".to_string())?;
            return if oid == ED25519 {
                ed25519_dalek::VerifyingKey::from_bytes(&raw)
                    .map(Public::Ed25519)
                    .map_err(|_| "the bytes are no point on Ed25519".to_string())
            } else {
                Ok(Public::X25519(x25519_dalek::PublicKey::from(raw)))
            };
        }
        if oid == EC_PUBLIC_KEY {
            if let Ok(key) = p256::PublicKey::from_public_key_der(der) {
                return Ok(Public::P256(key));
            }
            if let Ok(key) = p384::PublicKey::from_public_key_der(der) {
                return Ok(Public::P384(key));
            }
            return Err("the EC public key is on a curve other than P-256 and P-384".into());
        }
        if oid == RSA {
            return rsa::RsaPublicKey::from_public_key_der(der)
                .map(Public::Rsa)
                .map_err(|e| format!("the RSA public key does not read: {e}"));
        }
        Err(format!(
            "the public key is of an algorithm this module does not know ({oid})"
        ))
    }

    pub(crate) fn to_der(&self) -> Vec<u8> {
        match self {
            Public::Ed25519(key) => {
                curve25519_der(&SPKI_PREFIX, SPKI_OID_LAST, 0x70, key.as_bytes())
            }
            Public::X25519(key) => {
                curve25519_der(&SPKI_PREFIX, SPKI_OID_LAST, 0x6e, key.as_bytes())
            }
            Public::P256(key) => key
                .to_public_key_der()
                .expect("a P-256 key encodes")
                .into_vec(),
            Public::P384(key) => key
                .to_public_key_der()
                .expect("a P-384 key encodes")
                .into_vec(),
            Public::Rsa(key) => key
                .to_public_key_der()
                .expect("an RSA key encodes")
                .into_vec(),
        }
    }

    /// Whether `signature` is one `Private::sign` made of `message` with
    /// the private half of this key.
    pub(crate) fn verify(&self, message: &[u8], signature: &[u8], options: RsaOptions<'_>) -> bool {
        match self {
            Public::Ed25519(key) => ed25519_dalek::Signature::from_slice(signature)
                .is_ok_and(|signature| key.verify(message, &signature).is_ok()),
            Public::P256(key) => p256::ecdsa::Signature::from_slice(signature)
                .or_else(|_| p256::ecdsa::Signature::from_der(signature))
                .is_ok_and(|signature| {
                    p256::ecdsa::VerifyingKey::from(key)
                        .verify(message, &signature)
                        .is_ok()
                }),
            Public::P384(key) => p384::ecdsa::Signature::from_slice(signature)
                .or_else(|_| p384::ecdsa::Signature::from_der(signature))
                .is_ok_and(|signature| {
                    p384::ecdsa::VerifyingKey::from(key)
                        .verify(message, &signature)
                        .is_ok()
                }),
            Public::Rsa(key) => with_rsa_digest!(options.hash, D => {
                let hashed = <D as sha2::Digest>::digest(message);
                if options.pss {
                    let most = key.size().saturating_sub(<D as sha2::Digest>::output_size() + 2);
                    [<D as sha2::Digest>::output_size(), most, 0]
                        .into_iter()
                        .any(|salt| {
                            key.verify(rsa::Pss::new_with_salt::<D>(salt), &hashed, signature)
                                .is_ok()
                        })
                } else {
                    key.verify(rsa::Pkcs1v15Sign::new::<D>(), &hashed, signature)
                        .is_ok()
                }
            })
            .unwrap_or(false),
            Public::X25519(_) => false,
        }
    }

    /// Whether `signature` over `signed` is valid for this key under the
    /// certificate signature algorithm `algorithm`: RSA PKCS #1 v1.5 and
    /// ECDSA (in ASN.1) with SHA-1 or SHA-2, and Ed25519. RSA-PSS, whose
    /// parameters a certificate carries, is not checked and gives `false`.
    pub(crate) fn verify_certificate_signature(
        &self,
        algorithm: ObjectIdentifier,
        signed: &[u8],
        signature: &[u8],
    ) -> bool {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;

        let hash = match algorithm.to_string().as_str() {
            "1.2.840.113549.1.1.5" | "1.2.840.10045.4.1" => "Sha1",
            "1.2.840.113549.1.1.14" | "1.2.840.10045.4.3.1" => "Sha224",
            "1.2.840.113549.1.1.11" | "1.2.840.10045.4.3.2" => "Sha256",
            "1.2.840.113549.1.1.12" | "1.2.840.10045.4.3.3" => "Sha384",
            "1.2.840.113549.1.1.13" | "1.2.840.10045.4.3.4" => "Sha512",
            "1.3.101.112" => {
                return matches!(self, Public::Ed25519(_))
                    && self.verify(
                        signed,
                        signature,
                        RsaOptions {
                            hash: "Sha256",
                            pss: false,
                        },
                    );
            }
            _ => return false,
        };
        let is_rsa = algorithm.to_string().starts_with("1.2.840.113549.");
        match self {
            Public::Rsa(_) if is_rsa => {
                self.verify(signed, signature, RsaOptions { hash, pss: false })
            }
            Public::P256(key) if !is_rsa => {
                let Ok(digest) =
                    with_rsa_digest!(hash, D => <D as sha2::Digest>::digest(signed).to_vec())
                else {
                    return false;
                };
                p256::ecdsa::Signature::from_der(signature).is_ok_and(|signature| {
                    p256::ecdsa::VerifyingKey::from(key)
                        .verify_prehash(&digest, &signature)
                        .is_ok()
                })
            }
            Public::P384(key) if !is_rsa => {
                let Ok(digest) =
                    with_rsa_digest!(hash, D => <D as sha2::Digest>::digest(signed).to_vec())
                else {
                    return false;
                };
                p384::ecdsa::Signature::from_der(signature).is_ok_and(|signature| {
                    p384::ecdsa::VerifyingKey::from(key)
                        .verify_prehash(&digest, &signature)
                        .is_ok()
                })
            }
            _ => false,
        }
    }

    /// `message` encrypted with RSA-OAEP (RFC 8017) and `hash`, with fresh
    /// randomness.
    pub(crate) fn encrypt(&self, message: &[u8], hash: &str) -> Result<Vec<u8>, String> {
        let Public::Rsa(key) = self else {
            return Err(format!(
                "only an RSA key encrypts, found a key of kind {}; seal with a shared secret instead",
                self.kind()
            ));
        };
        with_rsa_digest!(hash, D => key
            .encrypt(&mut rand::rngs::OsRng, rsa::Oaep::new::<D>(), message)
            .map_err(|e| format!("RSA did not encrypt: {e}")))?
    }
}

fn curve25519_der(prefix: &[u8], oid_last: usize, oid_byte: u8, key: &[u8; 32]) -> Vec<u8> {
    let mut der = prefix.to_vec();
    der[oid_last] = oid_byte;
    der.extend_from_slice(key);
    der
}

/// The `der` bytes of a `PrivateKey` or `PublicKey` value, and the variant
/// of its `kind`.
pub(crate) fn key_fields<'a>(value: &'a Value, ty: &str) -> Result<(&'a str, &'a [u8]), String> {
    let Value::Struct(key) = value else {
        return Err(format!("expected a `{ty}`, got {value}"));
    };
    let field = |name: &str| {
        key.fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v)
    };
    match (field("kind"), field("der")) {
        (Some(Value::Enum(kind)), Some(Value::Bytes(der))) => Ok((kind.variant.as_str(), der)),
        _ => Err(format!("a `{ty}` has `kind: KeyKind` and `der: Bytes`")),
    }
}

/// The key a `PrivateKey` value holds, `Err` when its bytes do not hold a
/// key of its kind.
pub(crate) fn private_of(value: &Value) -> Result<Result<Private, String>, String> {
    let (kind, der) = key_fields(value, "PrivateKey")?;
    Ok(Private::from_der(der).and_then(|key| same_kind(kind, key.kind()).map(|()| key)))
}

pub(crate) fn public_of(value: &Value) -> Result<Result<Public, String>, String> {
    let (kind, der) = key_fields(value, "PublicKey")?;
    Ok(Public::from_der(der).and_then(|key| same_kind(kind, key.kind()).map(|()| key)))
}

fn same_kind(declared: &str, found: &str) -> Result<(), String> {
    if declared == found {
        Ok(())
    } else {
        Err(format!(
            "the key is of kind {declared} but its bytes hold a key of kind {found}"
        ))
    }
}

pub(crate) fn private_value(key: &Private) -> Value {
    key_value("PrivateKey", key.kind(), key.to_der())
}

pub(crate) fn public_value(key: &Public) -> Value {
    key_value("PublicKey", key.kind(), key.to_der())
}

fn key_value(ty: &str, kind: &str, der: Vec<u8>) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: ty.to_string(),
        fields: vec![
            (
                "kind".to_string(),
                Value::Enum(Arc::new(EnumVal {
                    enum_name: "KeyKind".to_string(),
                    variant: kind.to_string(),
                    data: EnumData::Unit,
                })),
            ),
            ("der".to_string(), Value::Bytes(Arc::new(der))),
        ],
    }))
}
