pub struct Error {
    pub message: String,
}

pub fn sha256(input: String) -> String
pub fn hmac_sha256(key: String, message: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}
