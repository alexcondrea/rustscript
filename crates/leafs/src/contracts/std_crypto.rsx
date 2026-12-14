pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
}

// The hash functions `hash`, `hmac` and `hkdf` compute: SHA-2 (FIPS
// 180-4). MD5, SHA-1, SHA-224 and SHA-3 are the leaf `crypto_pki`.
pub enum Hash {
    Sha256,
    Sha384,
    Sha512,
}

// The digest of `data`: 32 bytes for `Hash::Sha256`.
pub fn hash(data: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// HMAC (RFC 2104) of `message` under `key`, as long as the hash's digest.
pub fn hmac(key: Bytes, message: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// Whether `a` and `b` are the same bytes, in a time that depends only on
// their lengths: compare a secret (a MAC, a token) this way, never with
// `==`, which stops at the first difference and tells an attacker where.
pub fn constant_time_equal(a: Bytes, b: Bytes) -> Bool
// `length` bytes of key material derived from `secret` with HKDF (RFC
// 5869); `salt` and `info` may be empty. `Invalid` for more than 255
// digests of the hash.
pub fn hkdf(secret: Bytes, salt: Bytes, info: Bytes, length: Int, algorithm: Hash = Hash::Sha256) -> Result<Bytes, Error>
    requires length >= 0 else "`length` is the number of bytes to derive, 0 or more"
// Whether `password` is the one an Argon2id `hash` was made from.
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}
