# Cryptography (`std/crypto`)

What only computes is a **function of the module**: hashes, HMAC, checks of passwords. It takes and gives `Bytes` (`Bytes.from_utf8(text)` turns a text into bytes, `digest.to_hex()` and `digest.to_base64()` write them as text) and needs no `!`. What draws on the system's randomness is a **method of the capability `Crypto`** and requires `!Crypto`, so a test fixes it with `mock Crypto`.

```rust
use std/crypto::{Hash}

pub fn etag(body: String) -> String {
    crypto::hash(Bytes.from_utf8(body)).to_hex()
}

pub fn signature(secret: Bytes, payload: Bytes) -> String {
    crypto::hmac(secret, payload, Hash::Sha512).to_base64_url(false)
}
```

## Hashes

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// SHA-2 (FIPS 180-4), SHA-3 (FIPS 202), and SHA-1 and MD5, which are
// broken for signatures and kept for checksums and old protocols.
pub enum Hash {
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

// The digest of `data`: 32 bytes for `Hash::Sha256`.
pub fn hash(data: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// HMAC (RFC 2104) of `message` under `key`, as long as the hash's digest.
pub fn hmac(key: Bytes, message: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// `length` bytes of SHAKE128 or SHAKE256 (FIPS 202); another strength
// is a compile error where it is a literal.
pub fn shake(data: Bytes, length: Int, strength: Int = 256) -> Bytes
```

## Passwords and tokens

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// Whether `password` is the one an Argon2id `hash` was made from.
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    // An Argon2id hash with a fresh salt, in the PHC text format.
    fn hash_password(password: String) -> Result<String, Error>
    // `bytes` random bytes as hex text; `Bytes.from_hex` reads them back.
    fn random_token(bytes: Int = 32) -> String
}
```
