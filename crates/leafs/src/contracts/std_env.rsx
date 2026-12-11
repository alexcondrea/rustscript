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

// The arguments of a program taken apart by `env::parse_args`.
pub struct Args {
    // `--name=value` as `"name": "value"`, `--name` as `"name": "true"`.
    pub flags: Map<String, String>,
    // Every other argument, in order, and all of them after `--`.
    pub positional: List<String>,
}

// The flags and the other arguments of `args`, usually `Env.args()`. A
// flag is `--name=value` or `--name`; there is no `--name value`, which
// could not be told from a flag followed by an argument. `-`, negative
// numbers and everything after `--` are positional. A flag given twice,
// `--` followed by `=` or `-`, and a short flag such as `-v` are `Invalid`.
pub fn parse_args(args: List<String>) -> Result<Args, Error>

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
