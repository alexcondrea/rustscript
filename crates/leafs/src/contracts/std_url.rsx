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

// `scheme://user@host:port/path?query#fragment`. `user`, `path` and
// `fragment` are kept as written, escapes included; `query` holds every
// value of every key, decoded. A reference such as `/items?page=2` has an
// empty `scheme` and `host`.
pub struct Url {
    pub scheme: String = "",
    pub user: String = "",
    pub host: String = "",
    pub port: Int? = None,
    pub path: String = "",
    pub query: Map<String, List<String>> = {},
    pub fragment: String = "",
}

pub fn parse(text: String) -> Result<Url, Error>
pub fn build(url: Url) -> String
pub fn parse_query(query: String) -> Map<String, List<String>>
pub fn build_query(query: Map<String, List<String>>) -> String
// A key or a value of a query: a space is `+`.
pub fn escape(text: String) -> String
pub fn unescape(text: String) -> Result<String, Error>
// One segment of a path: `/` is escaped, a space is `%20`.
pub fn escape_path(segment: String) -> String
pub fn unescape_path(segment: String) -> Result<String, Error>
