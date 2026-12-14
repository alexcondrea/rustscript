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

// An `Error` wraps the one it was caused by in `cause`:
// `Error { message: "load config", kind: e.kind, cause: Some(e) }`.
// The cause is the field itself; these two walk the whole chain.

// Whether `error` or any error in its chain of causes has `kind`.
pub fn has_kind(error: Error, kind: ErrorKind) -> Bool
// The last error of the chain: the one that has no cause; `error` itself
// when it has none.
pub fn root(error: Error) -> Error
