//! Bytes written as text and read back: base64 and base32 (RFC 4648) and
//! hexadecimal.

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
];

/// `data.to_base64()` and the other methods of [`ENCODE_METHODS`]; `padded`
/// is ignored by `to_hex`.
pub(crate) fn encode(method: &str, data: &[u8], padded: bool) -> String {
    match method {
        "to_base64" => encode_bits(data, BASE64, 6, padded),
        "to_base64_url" => encode_bits(data, BASE64_URL, 6, padded),
        "to_base32" => encode_bits(data, BASE32, 5, padded),
        "to_base32_hex" => encode_bits(data, BASE32_HEX, 5, padded),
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
    fn text_an_encoding_cannot_write_is_none() {
        let bad = [
            ("from_base64", "Z"),
            ("from_base64", "Zg="),
            ("from_base64", "Zm9v!"),
            ("from_base64", "Zg==="),
            ("from_base32", "MZX"),
            ("from_hex", "abc"),
            ("from_hex", "zz"),
        ];
        for (method, text) in bad {
            assert_eq!(decode(method, text), None, "{method}({text})");
        }
    }
}
