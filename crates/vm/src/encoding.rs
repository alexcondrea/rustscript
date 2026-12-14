//! Bytes written as text and read back: base64 and base32 (RFC 4648),
//! hexadecimal and quoted-printable (RFC 2045).

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const BASE32_HEX: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";

/// The `Bytes` methods that write the bytes as text.
pub(crate) const ENCODE_METHODS: &[&str] = &[
    "to_base32",
    "to_base32_hex",
    "to_base64",
    "to_base64_url",
    "to_hex",
    "to_quoted_printable",
];

/// `data.to_base64()` and the other methods of [`ENCODE_METHODS`]; `padded`
/// is ignored by `to_hex`.
pub(crate) fn encode(method: &str, data: &[u8], padded: bool) -> String {
    match method {
        "to_base64" => encode_bits(data, BASE64, 6, padded),
        "to_base64_url" => encode_bits(data, BASE64_URL, 6, padded),
        "to_base32" => encode_bits(data, BASE32, 5, padded),
        "to_base32_hex" => encode_bits(data, BASE32_HEX, 5, padded),
        "to_quoted_printable" => encode_quoted_printable(data),
        _ => data.iter().map(|byte| format!("{byte:02x}")).collect(),
    }
}

/// `Bytes.from_base64(text)` and the other readers: `None` for a text the
/// encoding cannot have written. Padding may be there or not.
pub(crate) fn decode(method: &str, text: &str) -> Option<Vec<u8>> {
    match method {
        "from_base64" => decode_bits(text, BASE64, 6),
        "from_base64_url" => decode_bits(text, BASE64_URL, 6),
        "from_base32" => decode_bits(text, BASE32, 5),
        "from_base32_hex" => decode_bits(text, BASE32_HEX, 5),
        "from_quoted_printable" => decode_quoted_printable(text),
        _ => decode_hex(text),
    }
}

/// The characters of one block: 4 for base64, 8 for base32.
fn block_len(bits: u32) -> usize {
    if bits == 6 { 4 } else { 8 }
}

fn encode_bits(data: &[u8], alphabet: &[u8], bits: u32, padded: bool) -> String {
    let mask = (1u32 << bits) - 1;
    let mut out = String::with_capacity(data.len() * 8 / bits as usize + 8);
    let mut buffer: u32 = 0;
    let mut held: u32 = 0;
    for &byte in data {
        buffer = (buffer << 8) | u32::from(byte);
        held += 8;
        while held >= bits {
            held -= bits;
            out.push(alphabet[((buffer >> held) & mask) as usize] as char);
        }
        buffer &= (1 << held) - 1;
    }
    if held > 0 {
        out.push(alphabet[((buffer << (bits - held)) & mask) as usize] as char);
    }
    if padded {
        let block = block_len(bits);
        while !out.len().is_multiple_of(block) {
            out.push('=');
        }
    }
    out
}

fn decode_bits(text: &str, alphabet: &[u8], bits: u32) -> Option<Vec<u8>> {
    let block = block_len(bits);
    let body = text.trim_end_matches('=');
    let padding = text.len() - body.len();
    if padding > 0 && (!text.len().is_multiple_of(block) || padding >= block - 1) {
        return None;
    }
    // The lengths a last block can have: 8 bits never fill 1 base64
    // character, and 1, 3 or 6 base32 characters hold no whole byte.
    let rest = body.len() % block;
    let possible = if bits == 6 {
        rest != 1
    } else {
        !matches!(rest, 1 | 3 | 6)
    };
    if !possible {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * bits as usize / 8);
    let mut buffer: u32 = 0;
    let mut held: u32 = 0;
    for byte in body.bytes() {
        let value = alphabet.iter().position(|&c| c == byte)? as u32;
        buffer = (buffer << bits) | value;
        held += bits;
        if held >= 8 {
            held -= 8;
            out.push((buffer >> held) as u8);
            buffer &= (1 << held) - 1;
        }
    }
    Some(out)
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16)?;
            let low = (pair[1] as char).to_digit(16)?;
            Some((high * 16 + low) as u8)
        })
        .collect()
}

/// The longest line quoted-printable writes, soft line break included.
const QUOTED_PRINTABLE_LINE: usize = 76;

/// Quoted-printable: printable ASCII stays, every other byte, `=` and a
/// space or tab at the end of a line is `=XX`; a line break of the input is
/// `\r\n`, and a longer line is broken with `=` at the end.
fn encode_quoted_printable(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 3 / 2);
    let mut lines = data.split(|&byte| byte == b'\n').peekable();
    while let Some(line) = lines.next() {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let mut width = 0;
        for (at, &byte) in line.iter().enumerate() {
            let at_end = at + 1 == line.len();
            let literal = (byte.is_ascii_graphic() && byte != b'=')
                || (matches!(byte, b' ' | b'\t') && !at_end);
            let token = if literal {
                (byte as char).to_string()
            } else {
                format!("={byte:02X}")
            };
            let room = if at_end {
                QUOTED_PRINTABLE_LINE
            } else {
                QUOTED_PRINTABLE_LINE - 1
            };
            if width + token.len() > room {
                out.push_str("=\r\n");
                width = 0;
            }
            width += token.len();
            out.push_str(&token);
        }
        if lines.peek().is_some() {
            out.push_str("\r\n");
        }
    }
    out
}

fn decode_quoted_printable(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = line.trim_end_matches([' ', '\t']);
        // An escape ends in two hex digits, so a line that ends in `=` is
        // broken on purpose and goes on in the next one.
        let (line, soft) = match line.strip_suffix('=') {
            Some(rest) => (rest, true),
            None => (line, false),
        };
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'=' {
                let hex = line.get(at + 1..at + 3)?;
                out.push(
                    u8::from_str_radix(hex, 16)
                        .ok()
                        .filter(|_| hex.bytes().all(|d| d.is_ascii_hexdigit()))?,
                );
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        }
        if !soft && lines.peek().is_some() {
            out.extend_from_slice(b"\r\n");
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_4648_vectors_round_trip() {
        let cases = [
            ("", "", ""),
            ("f", "Zg==", "MY======"),
            ("fo", "Zm8=", "MZXQ===="),
            ("foo", "Zm9v", "MZXW6==="),
            ("foob", "Zm9vYg==", "MZXW6YQ="),
            ("fooba", "Zm9vYmE=", "MZXW6YTB"),
            ("foobar", "Zm9vYmFy", "MZXW6YTBOI======"),
        ];
        for (plain, base64, base32) in cases {
            assert_eq!(encode("to_base64", plain.as_bytes(), true), base64);
            assert_eq!(encode("to_base32", plain.as_bytes(), true), base32);
            assert_eq!(decode("from_base64", base64).unwrap(), plain.as_bytes());
            assert_eq!(decode("from_base32", base32).unwrap(), plain.as_bytes());
            let unpadded = base64.trim_end_matches('=');
            assert_eq!(decode("from_base64", unpadded).unwrap(), plain.as_bytes());
        }
    }

    #[test]
    fn quoted_printable_breaks_long_lines_and_reads_them_back() {
        let text = format!("{}é=\nend ", "a".repeat(80));
        let encoded = encode("to_quoted_printable", text.as_bytes(), true);

        assert_eq!(
            (
                encoded.lines().map(str::len).max(),
                decode("from_quoted_printable", &encoded)
            ),
            (Some(76), Some(text.replace('\n', "\r\n").into_bytes()))
        );
    }

    #[test]
    fn text_an_encoding_cannot_write_is_none() {
        let bad = [
            ("from_base64", "Z"),
            ("from_base64", "Zg="),
            ("from_base64", "Zm9v!"),
            ("from_base64", "Zg==="),
            ("from_base32", "MZX"),
            ("from_hex", "abc"),
            ("from_hex", "zz"),
            ("from_quoted_printable", "a=4"),
            ("from_quoted_printable", "a=ZZ"),
        ];
        for (method, text) in bad {
            assert_eq!(decode(method, text), None, "{method}({text})");
        }
    }
}
