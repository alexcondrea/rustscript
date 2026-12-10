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

pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
    // The next line of the standard input, without its `\n` or `\r\n`, for
    // a program that asks and waits for an answer; `None` once the input
    // has ended.
    fn read_line() -> String?
    // The rest of the standard input, whole, for a program that reads its
    // input piped in: `Env.read_input()?.lines()`.
    fn read_input() -> Result<String, Error>
}
