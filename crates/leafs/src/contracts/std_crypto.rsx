pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
}

// The hash functions `hash` and `hmac` compute: SHA-2 (FIPS 180-4), SHA-3
// (FIPS 202), and SHA-1 and MD5, which are broken for signatures and kept
// for checksums and old protocols.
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
// `length` bytes of SHAKE128 or SHAKE256 (FIPS 202) of `data`.
pub fn shake(data: Bytes, length: Int, strength: Int = 256) -> Bytes
    requires length >= 0 else "`length` is the number of bytes to make, 0 or more"
    requires strength == 128 || strength == 256 else "the strength is 128 (SHAKE128) or 256 (SHAKE256)"
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}
