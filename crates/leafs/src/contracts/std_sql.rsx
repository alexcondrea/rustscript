pub struct Error {
    pub message: String,
}

pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
}
