//! Native Cryptography Capability Leaf (`std/crypto`): SHA-256, HMAC-SHA256,
//! Argon2id password hashing/verification, and CSPRNG token generation.

use std::fmt::Write as _;
use std::sync::Arc;

use argon2::password_hash::{SaltString, rand_core::OsRng as ArgonOsRng};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use hmac::{Hmac, Mac};
use rand::RngCore;
use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, StructVal, Value};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// Builds the host capability handler for `Crypto`.
pub fn make_crypto_handler() -> HostCapabilityHandler {
    Arc::new(handle_crypto)
}

fn handle_crypto(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "sha256" => {
            let Some(Value::String(input)) = args.first() else {
                return Err("`crypto::sha256` expects `input: String`".into());
            };
            let digest = Sha256::digest(input.as_bytes());
            Ok(Value::String(Arc::new(to_hex(&digest))))
        }
        "hmac_sha256" => {
            let (Some(Value::String(key)), Some(Value::String(message))) =
                (args.first(), args.get(1))
            else {
                return Err(
                    "`crypto::hmac_sha256` expects `(key: String, message: String)`".into(),
                );
            };
            let mut mac = HmacSha256::new_from_slice(key.as_bytes())
                .map_err(|e| format!("invalid HMAC key: {e}"))?;
            mac.update(message.as_bytes());
            let bytes = mac.finalize().into_bytes();
            Ok(Value::String(Arc::new(to_hex(&bytes))))
        }
        "hash_password" => {
            let Some(Value::String(password)) = args.first() else {
                return Err("`Crypto.hash_password` expects `password: String`".into());
            };
            let salt = SaltString::generate(&mut ArgonOsRng);
            match Argon2::default().hash_password(password.as_bytes(), &salt) {
                Ok(hash) => Ok(Value::Result {
                    is_ok: true,
                    val: Box::new(Value::String(Arc::new(hash.to_string()))),
                }),
                Err(e) => Ok(make_crypto_err(ctx, e.to_string())),
            }
        }
        "verify_password" => {
            let (Some(Value::String(password)), Some(Value::String(hash))) =
                (args.first(), args.get(1))
            else {
                return Err(
                    "`crypto::verify_password` expects `(password: String, hash: String)`".into(),
                );
            };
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
                Some(Value::Int(n)) => {
                    if *n <= 0 {
                        0usize
                    } else {
                        (*n).min(4096) as usize
                    }
                }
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
        other => Err(format!("unknown method `Crypto.{other}`")),
    }
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn make_crypto_err(ctx: &CapabilityCallCtx<'_>, msg: String) -> Value {
    let err_val = if ctx.program.structs.contains_key("Error") {
        Value::Struct(Arc::new(StructVal {
            name: "Error".to_string(),
            fields: vec![("message".to_string(), Value::String(Arc::new(msg)))],
        }))
    } else {
        Value::String(Arc::new(msg))
    };
    Value::Result {
        is_ok: false,
        val: Box::new(err_val),
    }
}
