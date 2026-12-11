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

pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    // One statement; a trailing `;` or comment is fine. More than one is an `Err`.
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
    // Every statement in order, without parameters; stops at the first that fails,
    // and keeps the ones before it unless it runs inside `Sql.transaction`.
    fn execute_batch(sql: String) -> Result<(), Error>
    // Runs `body` in one transaction: `Ok` commits, `Err` or a runtime error rolls back.
    fn transaction<T>(body: fn() -> Result<T, Error>) -> Result<T, Error>
}
