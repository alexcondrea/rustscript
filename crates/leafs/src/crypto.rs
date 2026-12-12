//! `std/crypto`: hashes, HMAC and SHAKE as functions of the module;
//! Argon2id password hashing and CSPRNG tokens on the capability `Crypto`.
//!
//! Everything that only computes takes and gives `Bytes` and is a function
//! of the module; everything that draws on the system's randomness is a
//! method of `Crypto`, so a test can fix it with `mock`.

use std::fmt::Write as _;
use std::sync::Arc;

use crate::{crypto_certificate, crypto_create, crypto_crl, crypto_keys};
use aes_gcm::aead::{Aead, AeadCore, KeyInit, Payload};
use aes_gcm::{Aes128Gcm, Aes256Gcm};
use argon2::password_hash::{SaltString, rand_core::OsRng as ArgonOsRng};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use chacha20poly1305::ChaCha20Poly1305;
use hmac::{Mac, SimpleHmac};
use rand::RngCore;
use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};
use sha3::digest::{ExtendableOutput, Update, XofReader};

/// Builds the host capability handler for `Crypto` and the functions of
/// `std/crypto`.
pub fn make_crypto_handler() -> HostCapabilityHandler {
    Arc::new(handle_crypto)
}

/// The hash functions of `Hash`.
#[derive(Clone, Copy)]
pub(crate) enum Algorithm {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Sha3_224,
    Sha3_256,
    Sha3_384,
    Sha3_512,
}

/// Calls `$body` with `$d` bound to the `digest` type of `$algorithm`.
macro_rules! with_digest {
    ($algorithm:expr, $d:ident => $body:expr) => {
        match $algorithm {
            Algorithm::Md5 => {
                type $d = md5::Md5;
                $body
            }
            Algorithm::Sha1 => {
                type $d = sha1::Sha1;
                $body
            }
            Algorithm::Sha224 => {
                type $d = sha2::Sha224;
                $body
            }
            Algorithm::Sha256 => {
                type $d = sha2::Sha256;
                $body
            }
            Algorithm::Sha384 => {
                type $d = sha2::Sha384;
                $body
            }
            Algorithm::Sha512 => {
                type $d = sha2::Sha512;
                $body
            }
            Algorithm::Sha3_224 => {
                type $d = sha3::Sha3_224;
                $body
            }
            Algorithm::Sha3_256 => {
                type $d = sha3::Sha3_256;
                $body
            }
            Algorithm::Sha3_384 => {
                type $d = sha3::Sha3_384;
                $body
            }
            Algorithm::Sha3_512 => {
                type $d = sha3::Sha3_512;
                $body
            }
        }
    };
}

fn handle_crypto(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let method = ctx.method;
    let arg = Args { method, args };
    match method {
        "hash" => {
            let data = arg.bytes(0)?;
            let algorithm = arg.algorithm(1)?;
            Ok(bytes(digest(algorithm, data)))
        }
        "hmac" => {
            let key = arg.bytes(0)?;
            let message = arg.bytes(1)?;
            let algorithm = arg.algorithm(2)?;
            Ok(bytes(hmac(algorithm, key, message)))
        }
        "shake" => {
            let data = arg.bytes(0)?;
            let length = arg.count(1, "length")?;
            if length > MAX_SHAKE_LENGTH {
                return Err(format!(
                    "SHAKE makes at most {MAX_SHAKE_LENGTH} bytes at once, asked for {length}"
                ));
            }
            let strength = arg.int_or(2, 256)?;
            Ok(bytes(shake(data, length, strength)?))
        }
        "checksum" => {
            let data = arg.bytes(0)?;
            Ok(Value::Int(checksum(arg.variant(1, "Crc32")?, data)?))
        }
        "constant_time_equal" => {
            let a = arg.bytes(0)?;
            let b = arg.bytes(1)?;
            Ok(Value::Bool(bool::from(subtle::ConstantTimeEq::ct_eq(a, b))))
        }
        "hkdf" => {
            let secret = arg.bytes(0)?;
            let salt = arg.bytes(1)?;
            let info = arg.bytes(2)?;
            let length = arg.count(3, "length")?;
            let algorithm = arg.algorithm(4)?;
            Ok(answer(hkdf(algorithm, secret, salt, info, length)))
        }
        "pbkdf2" => {
            let password = arg.bytes(0)?;
            let salt = arg.bytes(1)?;
            let iterations = arg.count(2, "iterations")?;
            let length = arg.count(3, "length")?;
            if length > MAX_PBKDF2_LENGTH {
                return Err(format!(
                    "PBKDF2 derives at most {MAX_PBKDF2_LENGTH} bytes, asked for {length}"
                ));
            }
            let algorithm = arg.algorithm(4)?;
            let rounds = u32::try_from(iterations.max(1))
                .map_err(|_| format!("`iterations` is at most {}", u32::MAX))?;
            Ok(bytes(pbkdf2(algorithm, password, salt, rounds, length)))
        }
        "seal" => {
            let key = arg.bytes(0)?;
            let plaintext = arg.bytes(1)?;
            let associated = arg.bytes_or_empty(2)?;
            let cipher = arg.variant(3, "AesGcm")?;
            let mut nonce = [0u8; NONCE_LEN];
            rand::rngs::OsRng.fill_bytes(&mut nonce);
            Ok(answer(seal(cipher, key, &nonce, plaintext, associated)))
        }
        "open" => {
            let key = arg.bytes(0)?;
            let sealed = arg.bytes(1)?;
            let associated = arg.bytes_or_empty(2)?;
            let cipher = arg.variant(3, "AesGcm")?;
            Ok(answer(open(cipher, key, sealed, associated)))
        }
        "parse_private_key" => {
            let der = arg.bytes(0)?;
            Ok(invalid_or(
                crypto_keys::Private::from_der(der).map(|key| crypto_keys::private_value(&key)),
            ))
        }
        "parse_public_key" => {
            let der = arg.bytes(0)?;
            Ok(invalid_or(
                crypto_keys::Public::from_der(der).map(|key| crypto_keys::public_value(&key)),
            ))
        }
        "public_key" => {
            let key = crypto_keys::private_of(arg.value(0)?)?;
            Ok(invalid_or(
                key.map(|key| crypto_keys::public_value(&key.public())),
            ))
        }
        "generate_key" => {
            let kind = arg.variant(0, "Ed25519")?;
            let bits = usize::try_from(arg.int_or(1, 2048)?)
                .map_err(|_| "`bits` is 2048 or more".to_string())?;
            let key = crypto_keys::Private::generate(kind, bits)?;
            Ok(crypto_keys::private_value(&key))
        }
        "sign" => {
            let key = crypto_keys::private_of(arg.value(0)?)?;
            let message = arg.bytes(1)?;
            let options = arg.rsa_options(2)?;
            Ok(answer(key.and_then(|key| key.sign(message, options))))
        }
        "verify" => {
            let key = crypto_keys::public_of(arg.value(0)?)?;
            let message = arg.bytes(1)?;
            let signature = arg.bytes(2)?;
            let options = arg.rsa_options(3)?;
            Ok(Value::Bool(
                key.is_ok_and(|key| key.verify(message, signature, options)),
            ))
        }
        "encrypt" => {
            let key = crypto_keys::public_of(arg.value(0)?)?;
            let message = arg.bytes(1)?;
            let hash = arg.variant(2, "Sha256")?;
            Ok(answer(key.and_then(|key| key.encrypt(message, hash))))
        }
        "decrypt" => {
            let key = crypto_keys::private_of(arg.value(0)?)?;
            let ciphertext = arg.bytes(1)?;
            let hash = arg.variant(2, "Sha256")?;
            Ok(answer(key.and_then(|key| key.decrypt(ciphertext, hash))))
        }
        "shared_secret" => {
            let key = crypto_keys::private_of(arg.value(0)?)?;
            let peer = crypto_keys::public_of(arg.value(1)?)?;
            Ok(answer(key.and_then(|key| {
                peer.and_then(|peer| key.shared_secret(&peer))
            })))
        }
        "parse_certificate" => {
            let der = arg.bytes(0)?;
            Ok(invalid_or(
                crypto_certificate::parse(der).map(|certificate| certificate.to_value()),
            ))
        }
        "issued_by" => {
            let certificate = crypto_certificate::of_value(arg.value(0)?)?;
            let issuer = crypto_certificate::of_value(arg.value(1)?)?;
            Ok(Value::Bool(match (certificate, issuer) {
                (Ok(certificate), Ok(issuer)) => certificate.issued_by(&issuer),
                _ => false,
            }))
        }
        "system_roots" => Ok(crypto_certificate::system_roots()),
        "create_certificate" => {
            let issuer = match arg.args.get(3) {
                None | Some(Value::Option(None)) => None,
                Some(Value::Option(Some(issuer))) => Some(issuer.as_ref()),
                Some(other) => Some(other),
            };
            Ok(invalid_or(crypto_create::create_certificate(
                arg.value(0)?,
                arg.value(1)?,
                arg.value(2)?,
                issuer,
            )?))
        }
        "create_csr" => {
            let subject = arg.string(0)?;
            let key = arg.value(1)?;
            let names = [
                arg.list_or_empty(2)?,
                arg.list_or_empty(3)?,
                arg.list_or_empty(4)?,
                arg.list_or_empty(5)?,
            ];
            Ok(invalid_or(crypto_create::create_csr(subject, key, names)?))
        }
        "parse_crl" => {
            let der = arg.bytes(0)?;
            Ok(invalid_or(crypto_crl::parse(der).map(|crl| crl.to_value())))
        }
        "crl_issued_by" => {
            let crl = crypto_crl::of_value(arg.value(0)?)?;
            let issuer = crypto_certificate::of_value(arg.value(1)?)?;
            Ok(Value::Bool(match (crl, issuer) {
                (Ok(crl), Ok(issuer)) => crl.issued_by(&issuer),
                _ => false,
            }))
        }
        "create_crl" => {
            let Value::List(revoked) = arg.value(0)? else {
                return Err(
                    "`crypto::create_crl` takes `revoked` as a `List<RevokedCertificate>`"
                        .to_string(),
                );
            };
            let number = arg.string(1)?;
            let (Value::DateTime(this_update), Value::DateTime(next_update)) =
                (arg.value(2)?, arg.value(3)?)
            else {
                return Err(
                    "`crypto::create_crl` takes `this_update` and `next_update` as `DateTime`s"
                        .to_string(),
                );
            };
            Ok(invalid_or(crypto_create::create_crl(
                revoked,
                number,
                *this_update,
                *next_update,
                arg.value(4)?,
                arg.value(5)?,
            )?))
        }
        "parse_csr" => {
            let der = arg.bytes(0)?;
            Ok(invalid_or(crypto_create::parse_csr(der)))
        }
        "verify_chain" => {
            let leaf = crypto_certificate::of_value(arg.value(0)?)?;
            let intermediates = certificates(arg.value(1)?)?;
            let roots = certificates(arg.value(2)?)?;
            let Value::DateTime(at) = arg.value(3)? else {
                return Err("`crypto::verify_chain` takes `at` as a `DateTime`".to_string());
            };
            let host = match arg.args.get(4) {
                None | Some(Value::Option(None)) => None,
                Some(Value::Option(Some(host))) => match host.as_ref() {
                    Value::String(host) => Some(host.as_str()),
                    other => return Err(format!("`host` is a `String?`, found {other}")),
                },
                Some(Value::String(host)) => Some(host.as_str()),
                Some(other) => return Err(format!("`host` is a `String?`, found {other}")),
            };
            let crls = match arg.args.get(5) {
                None => Ok(Vec::new()),
                Some(crls) => crypto_crl::list_of(crls)?,
            };
            let outcome = leaf.and_then(|leaf| {
                let intermediates = intermediates?;
                let roots = roots?;
                crypto_certificate::verify_chain(&leaf, &intermediates, &roots, *at, host)?;
                crypto_crl::check_revocation(&leaf, &intermediates, &roots, &crls?)
            });
            Ok(match outcome {
                Ok(()) => crate::make_ok_result(Value::Unit),
                Err(message) => {
                    crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID)
                }
            })
        }
        "hash_password" => {
            let password = arg.string(0)?;
            let salt = SaltString::generate(&mut ArgonOsRng);
            match Argon2::default().hash_password(password.as_bytes(), &salt) {
                Ok(hash) => Ok(crate::make_ok_result(Value::String(Arc::new(
                    hash.to_string(),
                )))),
                Err(e) => Ok(crate::std_error_result(e.to_string())),
            }
        }
        "verify_password" => {
            let password = arg.string(0)?;
            let hash = arg.string(1)?;
            let ok = PasswordHash::new(hash)
                .map(|parsed| {
                    Argon2::default()
                        .verify_password(password.as_bytes(), &parsed)
                        .is_ok()
                })
                .unwrap_or(false);
            Ok(Value::Bool(ok))
        }
        "random_token" => {
            let byte_len = match args.first() {
                Some(Value::Int(n)) => (*n).clamp(0, 4096) as usize,
                None => 32usize,
                Some(other) => {
                    return Err(format!(
                        "`Crypto.random_token` expects `bytes: Int`, got {other}"
                    ));
                }
            };
            let mut buf = vec![0u8; byte_len];
            rand::rngs::OsRng.fill_bytes(&mut buf);
            Ok(Value::String(Arc::new(to_hex(&buf))))
        }
        other => Err(format!("unknown function `crypto::{other}`")),
    }
}

/// The arguments of one call, read by position with the call's name in
/// every complaint.
pub(crate) struct Args<'a> {
    pub(crate) method: &'a str,
    pub(crate) args: &'a [Value],
}

impl<'a> Args<'a> {
    pub(crate) fn bytes(&self, at: usize) -> Result<&'a [u8], String> {
        match self.args.get(at) {
            Some(Value::Bytes(data)) => Ok(data.as_slice()),
            other => Err(self.expected("Bytes", at, other)),
        }
    }

    pub(crate) fn value(&self, at: usize) -> Result<&'a Value, String> {
        self.args
            .get(at)
            .ok_or_else(|| format!("`crypto::{}` misses argument {}", self.method, at + 1))
    }

    /// The `hash` and `padding` arguments of `sign` and `verify` from
    /// position `at` on.
    pub(crate) fn rsa_options(&self, at: usize) -> Result<crypto_keys::RsaOptions<'a>, String> {
        Ok(crypto_keys::RsaOptions {
            hash: self.variant(at, "Sha256")?,
            pss: match self.variant(at + 1, "Pss")? {
                "Pss" => true,
                "Pkcs1v15" => false,
                other => return Err(format!("`RsaPadding` has no variant `{other}`")),
            },
        })
    }

    /// A list that may be left out, empty then.
    pub(crate) fn list_or_empty(&self, at: usize) -> Result<&'a [Value], String> {
        match self.args.get(at) {
            None => Ok(&[]),
            Some(Value::List(items)) => Ok(items.as_slice()),
            other => Err(self.expected("List", at, other)),
        }
    }

    /// Bytes that may be left out, empty then.
    pub(crate) fn bytes_or_empty(&self, at: usize) -> Result<&'a [u8], String> {
        match self.args.get(at) {
            None => Ok(&[]),
            Some(_) => self.bytes(at),
        }
    }

    pub(crate) fn string(&self, at: usize) -> Result<&'a str, String> {
        match self.args.get(at) {
            Some(Value::String(text)) => Ok(text.as_str()),
            other => Err(self.expected("String", at, other)),
        }
    }

    pub(crate) fn int_or(&self, at: usize, default: i64) -> Result<i64, String> {
        match self.args.get(at) {
            None => Ok(default),
            Some(Value::Int(n)) => Ok(*n),
            other => Err(self.expected("Int", at, other)),
        }
    }

    /// An `Int` that counts something, 0 or more.
    pub(crate) fn count(&self, at: usize, name: &str) -> Result<usize, String> {
        match self.args.get(at) {
            Some(Value::Int(n)) => {
                usize::try_from(*n).map_err(|_| format!("`{name}` is 0 or more, found {n}"))
            }
            other => Err(self.expected("Int", at, other)),
        }
    }

    /// The variant of an enum argument, `default` when it is left out.
    pub(crate) fn variant(&self, at: usize, default: &'a str) -> Result<&'a str, String> {
        match self.args.get(at) {
            None => Ok(default),
            Some(Value::Enum(e)) => Ok(e.variant.as_str()),
            other => Err(self.expected("an enum", at, other)),
        }
    }

    pub(crate) fn algorithm(&self, at: usize) -> Result<Algorithm, String> {
        algorithm_of(self.variant(at, "Sha256")?)
    }

    fn expected(&self, ty: &str, at: usize, found: Option<&Value>) -> String {
        match found {
            Some(value) => format!(
                "`crypto::{}` expects `{ty}` as argument {}, got {value}",
                self.method,
                at + 1
            ),
            None => format!(
                "`crypto::{}` expects `{ty}` as argument {}",
                self.method,
                at + 1
            ),
        }
    }
}

fn algorithm_of(variant: &str) -> Result<Algorithm, String> {
    Ok(match variant {
        "Md5" => Algorithm::Md5,
        "Sha1" => Algorithm::Sha1,
        "Sha224" => Algorithm::Sha224,
        "Sha256" => Algorithm::Sha256,
        "Sha384" => Algorithm::Sha384,
        "Sha512" => Algorithm::Sha512,
        "Sha3_224" => Algorithm::Sha3_224,
        "Sha3_256" => Algorithm::Sha3_256,
        "Sha3_384" => Algorithm::Sha3_384,
        "Sha3_512" => Algorithm::Sha3_512,
        other => return Err(format!("`Hash` has no variant `{other}`")),
    })
}

fn digest(algorithm: Algorithm, data: &[u8]) -> Vec<u8> {
    with_digest!(algorithm, D => <D as sha2::Digest>::digest(data).to_vec())
}

fn hmac(algorithm: Algorithm, key: &[u8], message: &[u8]) -> Vec<u8> {
    with_digest!(algorithm, D => {
        let mut mac = <SimpleHmac<D> as Mac>::new_from_slice(key)
            .expect("HMAC takes a key of any length");
        Mac::update(&mut mac, message);
        mac.finalize().into_bytes().to_vec()
    })
}

fn shake(data: &[u8], length: usize, strength: i64) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; length];
    match strength {
        128 => {
            let mut hasher = sha3::Shake128::default();
            hasher.update(data);
            hasher.finalize_xof().read(&mut out);
        }
        256 => {
            let mut hasher = sha3::Shake256::default();
            hasher.update(data);
            hasher.finalize_xof().read(&mut out);
        }
        other => return Err(format!("the strength is 128 or 256, found {other}")),
    }
    Ok(out)
}

/// The checksum of `Checksum::<variant>`, 32-bit ones as their unsigned
/// value and 64-bit ones as their bit pattern.
fn checksum(variant: &str, data: &[u8]) -> Result<i64, String> {
    use crc::{CRC_32_ISCSI, CRC_32_ISO_HDLC, CRC_64_GO_ISO, CRC_64_XZ, Crc};

    const FNV32_OFFSET: u32 = 0x811c_9dc5;
    const FNV32_PRIME: u32 = 0x0100_0193;
    const FNV64_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV64_PRIME: u64 = 0x0000_0100_0000_01b3;

    Ok(match variant {
        "Crc32" => i64::from(Crc::<u32>::new(&CRC_32_ISO_HDLC).checksum(data)),
        "Crc32c" => i64::from(Crc::<u32>::new(&CRC_32_ISCSI).checksum(data)),
        "Crc64Iso" => Crc::<u64>::new(&CRC_64_GO_ISO).checksum(data) as i64,
        "Crc64Ecma" => Crc::<u64>::new(&CRC_64_XZ).checksum(data) as i64,
        "Adler32" => {
            let mut adler = adler2::Adler32::new();
            adler.write_slice(data);
            i64::from(adler.checksum())
        }
        "Fnv32" => i64::from(data.iter().fold(FNV32_OFFSET, |h, &b| {
            h.wrapping_mul(FNV32_PRIME) ^ u32::from(b)
        })),
        "Fnv32a" => i64::from(data.iter().fold(FNV32_OFFSET, |h, &b| {
            (h ^ u32::from(b)).wrapping_mul(FNV32_PRIME)
        })),
        "Fnv64" => data.iter().fold(FNV64_OFFSET, |h, &b| {
            h.wrapping_mul(FNV64_PRIME) ^ u64::from(b)
        }) as i64,
        "Fnv64a" => data.iter().fold(FNV64_OFFSET, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(FNV64_PRIME)
        }) as i64,
        other => return Err(format!("`Checksum` has no variant `{other}`")),
    })
}

fn hkdf(
    algorithm: Algorithm,
    secret: &[u8],
    salt: &[u8],
    info: &[u8],
    length: usize,
) -> Result<Vec<u8>, String> {
    with_digest!(algorithm, D => {
        let most = 255 * <D as sha2::Digest>::output_size();
        if length > most {
            return Err(format!(
                "HKDF makes at most {most} bytes with this hash, asked for {length}"
            ));
        }
        let mut out = vec![0u8; length];
        hkdf::SimpleHkdf::<D>::new(Some(salt), secret)
            .expand(info, &mut out)
            .expect("the length is within what HKDF makes");
        Ok(out)
    })
}

fn pbkdf2(
    algorithm: Algorithm,
    password: &[u8],
    salt: &[u8],
    rounds: u32,
    length: usize,
) -> Vec<u8> {
    with_digest!(algorithm, D => {
        let mut out = vec![0u8; length];
        pbkdf2::pbkdf2::<SimpleHmac<D>>(password, salt, rounds, &mut out)
            .expect("HMAC takes a key of any length");
        out
    })
}

/// The most bytes one call of `shake` makes.
const MAX_SHAKE_LENGTH: usize = 1 << 30;

/// The most bytes one call of `pbkdf2` derives.
const MAX_PBKDF2_LENGTH: usize = 1 << 20;

/// The bytes of the random nonce `seal` puts in front of what it seals.
const NONCE_LEN: usize = 12;

/// The bytes of the tag both ciphers put after the ciphertext.
const TAG_LEN: usize = 16;

/// `nonce`, then `plaintext` encrypted and authenticated with `associated`.
fn seal(
    cipher: &str,
    key: &[u8],
    nonce: &[u8; NONCE_LEN],
    plaintext: &[u8],
    associated: &[u8],
) -> Result<Vec<u8>, String> {
    let payload = Payload {
        msg: plaintext,
        aad: associated,
    };
    let sealed = with_aead(cipher, key, |aead| {
        aead.encrypt(nonce.into(), payload)
            .map_err(|_| "the bytes are too long to seal".to_string())
    })?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&sealed);
    Ok(out)
}

fn open(cipher: &str, key: &[u8], sealed: &[u8], associated: &[u8]) -> Result<Vec<u8>, String> {
    if sealed.len() < NONCE_LEN + TAG_LEN {
        return Err(format!(
            "sealed bytes are at least {} long: a {NONCE_LEN}-byte nonce and a {TAG_LEN}-byte tag",
            NONCE_LEN + TAG_LEN
        ));
    }
    let (nonce, ciphertext) = sealed.split_at(NONCE_LEN);
    let payload = Payload {
        msg: ciphertext,
        aad: associated,
    };
    with_aead(cipher, key, |aead| {
        aead.decrypt(nonce.into(), payload).map_err(|_| {
            "the bytes were not sealed with this key and associated data, or were changed"
                .to_string()
        })
    })
}

/// Runs `body` with the cipher `Cipher::<cipher>` under `key`.
fn with_aead<T>(
    cipher: &str,
    key: &[u8],
    body: impl FnOnce(&dyn NonceTwelveAead) -> Result<T, String>,
) -> Result<T, String> {
    match (cipher, key.len()) {
        ("AesGcm", 16) => body(&Aes128Gcm::new(key.into())),
        ("AesGcm", 24) => body(&Aes192Gcm::new(key.into())),
        ("AesGcm", 32) => body(&Aes256Gcm::new(key.into())),
        ("AesGcm", other) => Err(format!(
            "an AES key is 16, 24 or 32 bytes long, found {other}"
        )),
        ("ChaCha20Poly1305", 32) => body(&ChaCha20Poly1305::new(key.into())),
        ("ChaCha20Poly1305", other) => Err(format!(
            "a ChaCha20-Poly1305 key is 32 bytes long, found {other}"
        )),
        (other, _) => Err(format!("`Cipher` has no variant `{other}`")),
    }
}

type Aes192Gcm = aes_gcm::AesGcm<aes_gcm::aes::Aes192, aes_gcm::aead::consts::U12>;

/// The one shape of `encrypt` and `decrypt` both ciphers share, with a
/// 12-byte nonce.
trait NonceTwelveAead {
    fn encrypt(
        &self,
        nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>,
        payload: Payload<'_, '_>,
    ) -> Result<Vec<u8>, aes_gcm::Error>;
    fn decrypt(
        &self,
        nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>,
        payload: Payload<'_, '_>,
    ) -> Result<Vec<u8>, aes_gcm::Error>;
}

impl<A: Aead + AeadCore<NonceSize = aes_gcm::aead::consts::U12>> NonceTwelveAead for A {
    fn encrypt(
        &self,
        nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>,
        payload: Payload<'_, '_>,
    ) -> Result<Vec<u8>, aes_gcm::Error> {
        Aead::encrypt(self, nonce, payload)
    }

    fn decrypt(
        &self,
        nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>,
        payload: Payload<'_, '_>,
    ) -> Result<Vec<u8>, aes_gcm::Error> {
        Aead::decrypt(self, nonce, payload)
    }
}

/// The certificates of a `List<Certificate>`; the inner `Err` names one
/// whose `der` holds none.
fn certificates(value: &Value) -> Result<Result<Vec<crypto_certificate::Parsed>, String>, String> {
    let Value::List(items) = value else {
        return Err(format!("expected a `List<Certificate>`, got {value}"));
    };
    let mut parsed = Vec::with_capacity(items.len());
    for item in items.iter() {
        match crypto_certificate::of_value(item)? {
            Ok(certificate) => parsed.push(certificate),
            Err(message) => return Ok(Err(message)),
        }
    }
    Ok(Ok(parsed))
}

/// `Ok(value)`, or an `Invalid` error with the message.
fn invalid_or(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(value) => crate::make_ok_result(value),
        Err(message) => crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID),
    }
}

/// `Ok(bytes)`, or an `Invalid` error with the message.
pub(crate) fn answer(outcome: Result<Vec<u8>, String>) -> Value {
    match outcome {
        Ok(data) => crate::make_ok_result(bytes(data)),
        Err(message) => crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID),
    }
}

pub(crate) fn bytes(data: Vec<u8>) -> Value {
    Value::Bytes(Arc::new(data))
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}
