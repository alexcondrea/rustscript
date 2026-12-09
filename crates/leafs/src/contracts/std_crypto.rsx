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

pub fn sha256(input: String) -> String
pub fn hmac_sha256(key: String, message: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}
