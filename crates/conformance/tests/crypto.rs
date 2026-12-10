//! `std/crypto`: hashes, HMAC and SHAKE checked against published test
//! vectors, and the former spellings `sha256`/`hmac_sha256`.

use rsc_conformance::{check_source, run_source, run_test_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/crypto::{{Hash, Checksum, Error, ErrorKind}}\n\nfn main() -> Result<(), Error> {{\n    let abc = Bytes.from_utf8(\"abc\")\n{body}\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

fn hex_of(expression: &str) -> String {
    printed(&format!("    println({expression}.to_hex())"))
}

/// The message and the help of the one error of `source`.
fn only(source: &str) -> (String, String) {
    let mut diagnostics = check_source(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let diagnostic = diagnostics.remove(0);
    (diagnostic.message, diagnostic.help.unwrap_or_default())
}

#[test]
fn sha256_is_the_default_hash() {
    assert_eq!(
        hex_of("crypto::hash(abc)"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn every_hash_gives_its_published_digest_of_abc() {
    let cases = [
        ("Md5", "900150983cd24fb0d6963f7d28e17f72"),
        ("Sha1", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (
            "Sha224",
            "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7",
        ),
        (
            "Sha384",
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
        ),
        (
            "Sha512",
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
        (
            "Sha3_224",
            "e642824c3f8cf24ad09234ee7d3c766fc9a3a5168d0c94ad73b46fdf",
        ),
        (
            "Sha3_256",
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532",
        ),
        (
            "Sha3_384",
            "ec01498288516fc926459f58e2c6ad8df9b473cb0fc08c2596da7cf0e49be4b298d88cea927ac7f539f1edf228376d25",
        ),
        (
            "Sha3_512",
            "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0",
        ),
    ];

    let wrong: Vec<&str> = cases
        .iter()
        .filter(|(algorithm, digest)| {
            hex_of(&format!("crypto::hash(abc, Hash::{algorithm})")) != *digest
        })
        .map(|(algorithm, _)| *algorithm)
        .collect();

    assert_eq!(wrong, Vec::<&str>::new());
}

#[test]
fn hmac_gives_the_rfc_4231_tag() {
    // RFC 4231, test case 2.
    assert_eq!(
        hex_of(
            r#"crypto::hmac(Bytes.from_utf8("Jefe"), Bytes.from_utf8("what do ya want for nothing?"), Hash::Sha512)"#
        ),
        "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
    );
}

#[test]
fn hmac_with_sha256_by_default() {
    assert_eq!(
        hex_of(
            r#"crypto::hmac(Bytes.from_utf8("Jefe"), Bytes.from_utf8("what do ya want for nothing?"))"#
        ),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn shake_gives_as_many_bytes_as_asked() {
    assert_eq!(
        printed(
            r#"    println("${crypto::shake(Bytes.from_utf8(""), 8, 128).to_hex()} ${crypto::shake(abc, 100).len()}")"#
        ),
        "7f9c2ba4e88f827d 100"
    );
}

#[test]
fn shake_of_another_strength_is_a_compile_error() {
    let (message, help) = only(
        "use std/crypto\n\npub fn probe() -> Bytes {\n    crypto::shake(Bytes.from_utf8(\"a\"), 4, 512)\n}\n",
    );

    assert_eq!(
        (message.as_str(), help.as_str()),
        (
            "`crypto::shake` requires `strength == 128 || strength == 256`",
            "the strength is 128 (SHAKE128) or 256 (SHAKE256)"
        )
    );
}

#[test]
fn the_former_sha256_shows_the_call_to_write() {
    assert_eq!(
        only("use std/crypto\n\npub fn digest(text: String) -> String {\n    crypto::sha256(text)\n}\n"),
        (
            "`crypto::sha256` was replaced by `crypto::hash`".to_string(),
            "write `crypto::hash(Bytes.from_utf8(text)).to_hex()`: hashes take and give `Bytes`, and `Hash::Sha256` is the default algorithm".to_string()
        )
    );
}

#[test]
fn the_former_hmac_sha256_shows_the_call_to_write() {
    assert_eq!(
        only("use std/crypto\n\npub fn tag(key: String, text: String) -> String {\n    crypto::hmac_sha256(key, text)\n}\n").0,
        "`crypto::hmac_sha256` was replaced by `crypto::hmac`"
    );
}

#[test]
fn every_checksum_gives_its_published_value() {
    let cases = [
        ("Crc32", "\"123456789\"", "3421780262"),
        ("Crc32c", "\"123456789\"", "3808858755"),
        ("Crc64Iso", "\"123456789\"", "-5113460487230320639"),
        ("Crc64Ecma", "\"123456789\"", "-7395533204333446662"),
        ("Adler32", "\"Wikipedia\"", "300286872"),
        ("Fnv32", "\"a\"", "84696446"),
        ("Fnv32a", "\"a\"", "3826002220"),
        ("Fnv64", "\"a\"", "-5808590958014384194"),
        ("Fnv64a", "\"a\"", "-5808556873153909620"),
    ];

    let wrong: Vec<String> = cases
        .iter()
        .map(|(algorithm, text, expected)| {
            (
                algorithm,
                printed(&format!(
                    "    println(\"${{crypto::checksum(Bytes.from_utf8({text}), Checksum::{algorithm})}}\")"
                )),
                expected,
            )
        })
        .filter(|(_, found, expected)| found != *expected)
        .map(|(algorithm, found, _)| format!("{algorithm}: {found}"))
        .collect();

    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn crc32_is_the_default_checksum() {
    assert_eq!(
        printed(r#"    println("${crypto::checksum(Bytes.from_utf8("123456789"))}")"#),
        "3421780262"
    );
}

#[test]
fn constant_time_equal_compares_contents_and_lengths() {
    assert_eq!(
        printed(
            r#"    println("${crypto::constant_time_equal(abc, Bytes.from_utf8("abc"))} ${crypto::constant_time_equal(abc, Bytes.from_utf8("abd"))} ${crypto::constant_time_equal(abc, Bytes.from_utf8("ab"))}")"#
        ),
        "true false false"
    );
}

#[test]
fn hkdf_gives_the_rfc_5869_key() {
    // RFC 5869, test case 1.
    assert_eq!(
        printed(
            r#"    let secret = Bytes.from_hex("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b") ?? abc
    let salt = Bytes.from_hex("000102030405060708090a0b0c") ?? abc
    let info = Bytes.from_hex("f0f1f2f3f4f5f6f7f8f9") ?? abc
    println(crypto::hkdf(secret, salt, info, 42)?.to_hex())"#
        ),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
    );
}

#[test]
fn hkdf_past_255_digests_is_invalid() {
    assert_eq!(
        printed(
            r#"    match crypto::hkdf(abc, abc, abc, 255 * 20 + 1, Hash::Sha1) {
        Ok(_) => println("derived"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true HKDF makes at most 5100 bytes with this hash, asked for 5101"
    );
}

#[test]
fn pbkdf2_gives_the_published_keys() {
    // RFC 6070 (SHA-1) and the matching SHA-256 vector.
    assert_eq!(
        printed(
            r#"    let password = Bytes.from_utf8("password")
    let salt = Bytes.from_utf8("salt")
    println("${crypto::pbkdf2(password, salt, 2, 20, Hash::Sha1).to_hex()} ${crypto::pbkdf2(password, salt, 1, 32).to_hex()}")"#
        ),
        "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957 120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
}

#[test]
fn pbkdf2_without_iterations_is_a_compile_error() {
    assert_eq!(
        only("use std/crypto\n\npub fn key() -> Bytes {\n    crypto::pbkdf2(Bytes.from_utf8(\"pw\"), Bytes.from_utf8(\"salt\"), 0, 32)\n}\n").0,
        "`crypto::pbkdf2` requires `iterations >= 1`"
    );
}

fn sealed(body: &str) -> String {
    run_source(&format!(
        "use std/crypto::{{Crypto, Cipher, Error, ErrorKind}}\n\nfn main() -> Result<(), Error> !Crypto {{\n    let key = Bytes.from_hex(\"000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f\") ?? Bytes.from_utf8(\"\")\n    let note = Bytes.from_utf8(\"meet at noon\")\n{body}\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn open_reads_the_nist_aes_gcm_vector() {
    // NIST GCM test case 2: zero key, zero nonce, 16 zero bytes.
    assert_eq!(
        printed(
            r#"    let key = Bytes.from_hex("00000000000000000000000000000000") ?? abc
    let sealed = Bytes.from_hex("0000000000000000000000000388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf") ?? abc
    println(crypto::open(key, sealed)?.to_hex())"#
        ),
        "00000000000000000000000000000000"
    );
}

#[test]
fn sealed_bytes_open_with_each_cipher() {
    assert_eq!(
        sealed(
            r#"    let gcm = Crypto.seal(key, note)?
    let chacha = Crypto.seal(key, note, Bytes.from_utf8("order 7"), Cipher::ChaCha20Poly1305)?
    let again = Crypto.seal(key, note)?
    println("${gcm.len()} ${crypto::open(key, gcm)?.to_utf8()} ${crypto::open(key, chacha, Bytes.from_utf8("order 7"), Cipher::ChaCha20Poly1305)?.to_utf8()} ${gcm != again}")"#
        ),
        "40 meet at noon meet at noon true"
    );
}

#[test]
fn sealed_bytes_with_other_associated_data_are_invalid() {
    assert_eq!(
        sealed(
            r#"    let sealed = Crypto.seal(key, note, Bytes.from_utf8("order 7"))?
    match crypto::open(key, sealed, Bytes.from_utf8("order 8")) {
        Ok(_) => println("opened"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true the bytes were not sealed with this key and associated data, or were changed"
    );
}

#[test]
fn a_key_of_the_wrong_length_is_invalid() {
    assert_eq!(
        sealed(
            r#"    match Crypto.seal(note, note) {
        Ok(_) => println("sealed"),
        Err(e) => println(e.message),
    }"#
        ),
        "an AES key is 16, 24 or 32 bytes long, found 12"
    );
}

#[test]
fn a_test_fixes_the_nonce_by_replacing_seal() {
    let source = r#"
use std/crypto::{Crypto, Error}

fn ticket(key: Bytes) -> Result<String, Error> !Crypto {
    Ok(Crypto.seal(key, Bytes.from_utf8("seat 12"))?.to_hex())
}

test "the sealed ticket is what seal gave" {
    let found = mock Crypto {
        seal(_key, plaintext, _associated, _cipher) => Ok(plaintext)
    } in {
        ticket(Bytes.from_utf8("k"))
    }
    assert_eq(found, Ok(Bytes.from_utf8("seat 12").to_hex()))
    println("fixed")
}
"#;

    assert_eq!(run_test_source(source), Ok("fixed".to_string()));
}
