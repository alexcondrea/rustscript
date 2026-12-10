//! `std/crypto`: hashes, HMAC and SHAKE as functions of the module;
//! Argon2id password hashing and CSPRNG tokens on the capability `Crypto`.
//!
//! Everything that only computes takes and gives `Bytes` and is a function
//! of the module; everything that draws on the system's randomness is a
//! method of `Crypto`, so a test can fix it with `mock`.

use std::fmt::Write as _;
use std::sync::Arc;

use argon2::password_hash::{SaltString, rand_core::OsRng as ArgonOsRng};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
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
            let algorithm = arg.algorithm(4)?;
            let rounds = u32::try_from(iterations.max(1))
                .map_err(|_| format!("`iterations` is at most {}", u32::MAX))?;
            Ok(bytes(pbkdf2(algorithm, password, salt, rounds, length)))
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
        let mut out = vec![0u8; length];
        hkdf::SimpleHkdf::<D>::new(Some(salt), secret)
            .expand(info, &mut out)
            .map(|()| out)
            .map_err(|_| {
                let most = 255 * <D as sha2::Digest>::output_size();
                format!("HKDF makes at most {most} bytes with this hash, asked for {length}")
            })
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
