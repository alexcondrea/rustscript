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

pub struct ProcOutput {
    pub status: Int,
    pub stdout: String,
    pub stderr: String,
}

pub capability Proc {
    // Runs `program` with `args`, each handed over as it is (no shell), and
    // waits for it. `stdin` is what it reads, `dir` the folder it runs in,
    // `env` variables added to the ones this program has, and after
    // `timeout_ms` it is stopped and the call is an `Err`. A status other
    // than 0 is still `Ok`: the caller reads `status`.
    fn run(program: String, args: List<String> = [], stdin: String = "", dir: String = ".", env: Map<String, String> = {}, timeout_ms: Int? = None) -> Result<ProcOutput, Error>
}
