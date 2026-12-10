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

## Checksums and comparing secrets

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// Checksums for errors in transmission and storage, and hashes for hash
// tables, not for secrets: CRC-32 (IEEE, as in gzip, zip and PNG), CRC-32C
// (Castagnoli, as in iSCSI and ext4), CRC-64 (ISO and ECMA), Adler-32 (as
// in zlib), and FNV-1 and FNV-1a with 32 and 64 bits.
pub enum Checksum {
    Crc32,
    Crc32c,
    Crc64Iso,
    Crc64Ecma,
    Adler32,
    Fnv32,
    Fnv32a,
    Fnv64,
    Fnv64a,
}

// The checksum of `data`; a 32-bit one is its value from 0 up, a 64-bit
// one its 64 bits as an `Int`, negative when the highest bit is set.
pub fn checksum(data: Bytes, algorithm: Checksum = Checksum::Crc32) -> Int

// Whether `a` and `b` are the same bytes, in a time that depends only on
// their lengths: compare a secret (a MAC, a token) this way, never with
// `==`, which stops at the first difference and tells an attacker where.
pub fn constant_time_equal(a: Bytes, b: Bytes) -> Bool
```

A signed webhook is checked by making the tag again and comparing it in constant time:

```rust
use std/crypto

pub fn is_signed(secret: Bytes, body: Bytes, signature: String) -> Bool {
    let expected = crypto::hmac(secret, body).to_hex()
    crypto::constant_time_equal(Bytes.from_utf8(expected), Bytes.from_utf8(signature))
}
```

## Deriving keys

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// `length` bytes of key material derived from `secret` with HKDF (RFC
// 5869); `salt` and `info` may be empty. `Invalid` for more than 255
// digests of the hash.
pub fn hkdf(secret: Bytes, salt: Bytes, info: Bytes, length: Int, algorithm: Hash = Hash::Sha256) -> Result<Bytes, Error>
// `length` bytes of a key derived from a password with PBKDF2 (RFC 8018)
// over HMAC; fewer than one iteration is a compile error where it is a
// literal.
pub fn pbkdf2(password: Bytes, salt: Bytes, iterations: Int, length: Int, algorithm: Hash = Hash::Sha256) -> Bytes
```

For storing passwords `Crypto.hash_password` (Argon2id) is the one to use; PBKDF2 is for formats and protocols that prescribe it.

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
