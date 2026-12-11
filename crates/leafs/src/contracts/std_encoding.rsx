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

// A block of a PEM text: `-----BEGIN <label>-----`, optional `Key: Value`
// headers, the bytes in base64, `-----END <label>-----`.
pub struct PemBlock {
    pub label: String,
    pub headers: Map<String, String> = {},
    pub data: Bytes,
}

// One ASN.1 value in DER, as `parse_der` reads it and `build_der` writes
// it. A number that fits an `Int` is `Integer`, a larger one (a serial
// number, an RSA modulus) `BigInteger` with its big-endian two's
// complement bytes, with no needless leading byte (an unsigned number
// whose first byte is 80 or more gets a `00` in front). `BitString` counts its `length` in bits.
// `Tagged`/`TaggedBytes` are a context-specific `[number]`, constructed
// with values inside or primitive with its bytes. `Raw` is the whole
// encoding of an element of any other type (an `ENUMERATED`, a
// `BMPString`, an application tag), kept as read.
pub enum DerValue {
    Boolean(Bool),
    Integer(Int),
    BigInteger(Bytes),
    BitString { data: Bytes, length: Int },
    OctetString(Bytes),
    Null,
    ObjectIdentifier(String),
    Utf8String(String),
    PrintableString(String),
    Ia5String(String),
    UtcTime(DateTime),
    GeneralizedTime(DateTime),
    Sequence(List<DerValue>),
    Set(List<DerValue>),
    Tagged { number: Int, children: List<DerValue> },
    TaggedBytes { number: Int, data: Bytes },
    Raw(Bytes),
}

// The rows of a CSV text (RFC 4180), every row as long as the first.
pub fn parse_csv(text: String, separator: String = ",") -> Result<List<List<String>>, Error>
    requires separator.len() == 1 && separator != "\"" && separator != "\n" && separator != "\r" else "the separator is one character other than a quote or a line break, such as `\";\"` or `\"\\t\"`"
// Rows as CSV text, a field quoted where it needs to be, `\n` after each row.
pub fn build_csv(rows: List<List<String>>, separator: String = ",") -> String
    requires separator.len() == 1 && separator != "\"" && separator != "\n" && separator != "\r" else "the separator is one character other than a quote or a line break, such as `\";\"` or `\"\\t\"`"
// Rows as text in aligned columns, for a terminal or a log: each column
// as wide as its widest cell in characters, `gap` spaces between columns,
// `\n` after each row. A cell of a column listed in `align_right` (from
// 0, such as the column of amounts) is padded on its left; the last cell
// of a row aligned left gets no spaces after it.
pub fn build_table(rows: List<List<String>>, gap: Int = 2, align_right: List<Int> = []) -> String
    requires gap >= 0 else "`gap` is the number of spaces between columns, zero or more"
// Every block of a PEM text; text around the blocks is skipped.
pub fn parse_pem(text: String) -> Result<List<PemBlock>, Error>
pub fn build_pem(blocks: List<PemBlock>) -> String
// The one value DER bytes hold, such as a certificate or a key; the bytes
// of an `OctetString` or `BitString` stay bytes (read them with
// `parse_der` again). `Invalid`, with the byte, for data that is cut off,
// BER but not DER (an indefinite or needlessly long length, an integer
// with a needless leading byte), nested more than 64 deep or followed by
// more bytes.
pub fn parse_der(data: Bytes) -> Result<DerValue, Error>
// The value in DER, children in the order given. `Invalid` for what DER
// cannot hold: an object identifier that is not dotted numbers, a
// `UtcTime` outside 1950 to 2049 or with a fraction of a second, a
// character a `PrintableString` or an `Ia5String` does not allow, a
// `BigInteger` whose number fits an `Int` or that has a needless leading
// byte, a `Raw` of a type that has
// its own variant.
pub fn build_der(value: DerValue) -> Result<Bytes, Error>
