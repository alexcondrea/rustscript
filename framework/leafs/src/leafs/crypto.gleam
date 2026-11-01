// framework/leafs/src/leafs/crypto.gleam
// Platform Leaf: Cryptographic hashing, Argon2id password hashing, and CSPRNG token generation.

@external(javascript, "./crypto_ffi.mjs", "sha256")
pub fn sha256(data: String) -> String

@external(javascript, "./crypto_ffi.mjs", "hash_password")
pub fn hash_password(password: String) -> String

@external(javascript, "./crypto_ffi.mjs", "verify_password")
pub fn verify_password(password: String, hash: String) -> Bool

@external(javascript, "./crypto_ffi.mjs", "random_token")
pub fn random_token(prefix: String, length: Int) -> String
