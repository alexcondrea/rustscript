//! `std/crypto`: SHA-2 hashes, HMAC and HKDF as functions of the module;
//! Argon2id password hashing and CSPRNG tokens on the capability `Crypto`.
//!
//! Everything that only computes takes and gives `Bytes` and is a function
//! of the module; everything that draws on the system's randomness is a
//! method of `Crypto`, so a test can fix it with `mock`. Other hashes,
//! ciphers, keys and certificates are the leaf `crypto_pki`.

use std::fmt::Write as _;
use std::sync::Arc;

use argon2::password_hash::{SaltString, rand_core::OsRng as ArgonOsRng};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use hmac::{Mac, SimpleHmac};
use rand::RngCore;
use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

/// Builds the host capability handler for `Crypto` and the functions of
/// `std/crypto`.
pub fn make_crypto_handler() -> HostCapabilityHandler {
    Arc::new(handle_crypto)
}

/// The hash functions of `Hash`.
#[derive(Clone, Copy)]
enum Algorithm {
    Sha256,
    Sha384,
    Sha512,
}

/// Calls `$body` with `$d` bound to the `digest` type of `$algorithm`.
macro_rules! with_digest {
    ($algorithm:expr, $d:ident => $body:expr) => {
        match $algorithm {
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
            Ok(match hkdf(algorithm, secret, salt, info, length) {
                Ok(data) => crate::make_ok_result(bytes(data)),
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
struct Args<'a> {
    method: &'a str,
    args: &'a [Value],
}

impl<'a> Args<'a> {
    fn bytes(&self, at: usize) -> Result<&'a [u8], String> {
        match self.args.get(at) {
            Some(Value::Bytes(data)) => Ok(data.as_slice()),
            other => Err(self.expected("Bytes", at, other)),
        }
    }

    fn string(&self, at: usize) -> Result<&'a str, String> {
        match self.args.get(at) {
            Some(Value::String(text)) => Ok(text.as_str()),
            other => Err(self.expected("String", at, other)),
        }
    }

    /// An `Int` that counts something, 0 or more.
    fn count(&self, at: usize, name: &str) -> Result<usize, String> {
        match self.args.get(at) {
            Some(Value::Int(n)) => {
                usize::try_from(*n).map_err(|_| format!("`{name}` is 0 or more, found {n}"))
            }
            other => Err(self.expected("Int", at, other)),
        }
    }

    /// The variant of an enum argument, `default` when it is left out.
    fn variant(&self, at: usize, default: &'a str) -> Result<&'a str, String> {
        match self.args.get(at) {
            None => Ok(default),
            Some(Value::Enum(e)) => Ok(e.variant.as_str()),
            other => Err(self.expected("an enum", at, other)),
        }
    }

    fn algorithm(&self, at: usize) -> Result<Algorithm, String> {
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
        "Sha256" => Algorithm::Sha256,
        "Sha384" => Algorithm::Sha384,
        "Sha512" => Algorithm::Sha512,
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

fn bytes(data: Vec<u8>) -> Value {
    Value::Bytes(Arc::new(data))
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}
