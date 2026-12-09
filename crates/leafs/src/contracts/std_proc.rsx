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

pub struct ProcOutput {
    pub status: Int,
    pub stdout: String,
    pub stderr: String,
}

pub capability Proc {
    fn run(program: String, args: List<String> = []) -> Result<ProcOutput, Error>
}
