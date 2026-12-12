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

// A block of a PEM text: `-----BEGIN <label>-----`, optional `Key: Value`
// headers, the bytes in base64, `-----END <label>-----`.
pub struct PemBlock {
    pub label: String,
    pub headers: Map<String, String> = {},
    pub data: Bytes,
}

// The rows of a CSV text (RFC 4180), every row as long as the first.
pub fn parse_csv(text: String, separator: String = ",") -> Result<List<List<String>>, Error>
    requires separator.len() == 1 && separator != "\"" && separator != "\n" && separator != "\r" else "the separator is one character other than a quote or a line break, such as `\";\"` or `\"\\t\"`"
// Rows as CSV text, a field quoted where it needs to be, `\n` after each row.
pub fn build_csv(rows: List<List<String>>, separator: String = ",") -> String
    requires separator.len() == 1 && separator != "\"" && separator != "\n" && separator != "\r" else "the separator is one character other than a quote or a line break, such as `\";\"` or `\"\\t\"`"
// Every block of a PEM text; text around the blocks is skipped.
pub fn parse_pem(text: String) -> Result<List<PemBlock>, Error>
pub fn build_pem(blocks: List<PemBlock>) -> String
