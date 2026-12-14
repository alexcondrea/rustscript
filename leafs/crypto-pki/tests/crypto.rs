//! Hashes, checksums, key derivation, ciphers, keys and certificates of
//! the leaf, checked against published test vectors and OpenSSL through an
//! app that depends on it.

mod support;

use support::{check_source, run_source, run_test_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use crypto_pki::{{Hash, Checksum, Cipher, Error}}\nuse std/errors::{{ErrorKind}}\n\nfn main() -> Result<(), Error> {{\n    let abc = Bytes.from_utf8(\"abc\")\n{body}\n    Ok(())\n}}\n"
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
        hex_of("crypto_pki::hash(abc)"),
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
            hex_of(&format!("crypto_pki::hash(abc, Hash::{algorithm})")) != *digest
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
            r#"crypto_pki::hmac(Bytes.from_utf8("Jefe"), Bytes.from_utf8("what do ya want for nothing?"), Hash::Sha512)"#
        ),
        "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
    );
}

#[test]
fn hmac_with_sha256_by_default() {
    assert_eq!(
        hex_of(
            r#"crypto_pki::hmac(Bytes.from_utf8("Jefe"), Bytes.from_utf8("what do ya want for nothing?"))"#
        ),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn shake_gives_as_many_bytes_as_asked() {
    assert_eq!(
        printed(
            r#"    println("${crypto_pki::shake(Bytes.from_utf8(""), 8, 128).to_hex()} ${crypto_pki::shake(abc, 100).len()}")"#
        ),
        "7f9c2ba4e88f827d 100"
    );
}

#[test]
fn shake_of_another_strength_is_a_compile_error() {
    let (message, help) = only(
        "use crypto_pki\n\npub fn probe() -> Bytes {\n    crypto_pki::shake(Bytes.from_utf8(\"a\"), 4, 512)\n}\n",
    );

    assert_eq!(
        (message.as_str(), help.as_str()),
        (
            "`shake` requires `strength == 128 || strength == 256`",
            "the strength is 128 (SHAKE128) or 256 (SHAKE256)"
        )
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
                    "    println(\"${{crypto_pki::checksum(Bytes.from_utf8({text}), Checksum::{algorithm})}}\")"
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
        printed(r#"    println("${crypto_pki::checksum(Bytes.from_utf8("123456789"))}")"#),
        "3421780262"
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
    println(crypto_pki::hkdf(secret, salt, info, 42)?.to_hex())"#
        ),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
    );
}

#[test]
fn hkdf_past_255_digests_is_invalid() {
    assert_eq!(
        printed(
            r#"    match crypto_pki::hkdf(abc, abc, abc, 255 * 20 + 1, Hash::Sha1) {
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
    println("${crypto_pki::pbkdf2(password, salt, 2, 20, Hash::Sha1).to_hex()} ${crypto_pki::pbkdf2(password, salt, 1, 32).to_hex()}")"#
        ),
        "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957 120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
}

#[test]
fn pbkdf2_without_iterations_is_a_compile_error() {
    assert_eq!(
        only("use crypto_pki\n\npub fn key() -> Bytes {\n    crypto_pki::pbkdf2(Bytes.from_utf8(\"pw\"), Bytes.from_utf8(\"salt\"), 0, 32)\n}\n").0,
        "`pbkdf2` requires `iterations >= 1`"
    );
}

fn sealed(body: &str) -> String {
    run_source(&format!(
        "use crypto_pki::{{Pki, Cipher, Error}}\nuse std/errors::{{ErrorKind}}\n\nfn main() -> Result<(), Error> !Pki {{\n    let key = Bytes.from_hex(\"000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f\") ?? Bytes.from_utf8(\"\")\n    let note = Bytes.from_utf8(\"meet at noon\")\n{body}\n    Ok(())\n}}\n"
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
    println(crypto_pki::open(key, sealed)?.to_hex())"#
        ),
        "00000000000000000000000000000000"
    );
}

#[test]
fn sealed_bytes_open_with_each_cipher() {
    assert_eq!(
        sealed(
            r#"    let gcm = Pki.seal(key, note)?
    let chacha = Pki.seal(key, note, Bytes.from_utf8("order 7"), Cipher::ChaCha20Poly1305)?
    let again = Pki.seal(key, note)?
    println("${gcm.len()} ${crypto_pki::open(key, gcm)?.to_utf8()} ${crypto_pki::open(key, chacha, Bytes.from_utf8("order 7"), Cipher::ChaCha20Poly1305)?.to_utf8()} ${gcm != again}")"#
        ),
        "40 meet at noon meet at noon true"
    );
}

#[test]
fn sealed_bytes_with_other_associated_data_are_invalid() {
    assert_eq!(
        sealed(
            r#"    let sealed = Pki.seal(key, note, Bytes.from_utf8("order 7"))?
    match crypto_pki::open(key, sealed, Bytes.from_utf8("order 8")) {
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
            r#"    match Pki.seal(note, note) {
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
use crypto_pki::{Pki, Error}

fn ticket(key: Bytes) -> Result<String, Error> !Pki {
    Ok(Pki.seal(key, Bytes.from_utf8("seat 12"))?.to_hex())
}

test "the sealed ticket is what seal gave" {
    let found = mock Pki {
        seal(_key, plaintext, _associated, _cipher) => Ok(plaintext)
    } in {
        ticket(Bytes.from_utf8("k"))
    }
    assert_eq(found, Ok(Bytes.from_utf8("seat 12").to_hex()))
    println("fixed")
}
"#;

    assert_eq!(run_test_source(source), Ok(()));
}

fn keyed(body: &str) -> String {
    run_source(&format!(
        "use crypto_pki::{{Pki, KeyKind, PrivateKey, PublicKey, Error}}\nuse std/errors::{{ErrorKind}}\n\nfn hex(text: String) -> Bytes {{\n    Bytes.from_hex(text) ?? Bytes.from_utf8(\"\")\n}}\n\nfn main() -> Result<(), Error> !Pki {{\n    let message = Bytes.from_utf8(\"sample\")\n{body}\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn ed25519_signs_the_rfc_8032_vector() {
    // RFC 8032, section 7.1, test 1: the empty message.
    assert_eq!(
        keyed(
            r#"    let key = crypto_pki::parse_private_key(hex("302e020100300506032b6570042204209d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60"))?
    let public = crypto_pki::public_key(key)?
    let signature = Pki.sign(key, Bytes.from_utf8(""))?
    println("${public.der.slice(12).to_hex()} ${signature.to_hex()}")"#
        ),
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    );
}

#[test]
fn ecdsa_on_p256_signs_the_rfc_6979_vector() {
    // RFC 6979, A.2.5: P-256, SHA-256, the message "sample"; the key as
    // SEC1 DER.
    assert_eq!(
        keyed(
            r#"    let key = crypto_pki::parse_private_key(hex("30310201010420c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721a00a06082a8648ce3d030107"))?
    let signature = Pki.sign(key, message)?
    println("${key.kind == KeyKind::P256} ${signature.to_hex()} ${crypto_pki::verify(crypto_pki::public_key(key)?, message, signature)}")"#
        ),
        "true efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8 true"
    );
}

#[test]
fn x25519_agrees_on_the_rfc_7748_secret() {
    // RFC 7748, section 6.1: Alice's private key and Bob's public key.
    assert_eq!(
        keyed(
            r#"    let alice = crypto_pki::parse_private_key(hex("302e020100300506032b656e0422042077076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"))?
    let bob = crypto_pki::parse_public_key(hex("302a300506032b656e032100de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"))?
    println(crypto_pki::shared_secret(alice, bob)?.to_hex())"#
        ),
        "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"
    );
}

#[test]
fn generated_keys_sign_verify_and_agree() {
    let source = r#"
use crypto_pki::{Pki, KeyKind, PrivateKey, Error}

fn signs(kind: KeyKind) -> Result<Bool, Error> !Pki {
    let key = Pki.generate_key(kind)
    let message = Bytes.from_utf8("sample")
    let signature = Pki.sign(key, message)?
    let public = crypto_pki::public_key(key)?
    Ok(crypto_pki::verify(public, message, signature) && !crypto_pki::verify(public, Bytes.from_utf8("other"), signature))
}

fn agrees(kind: KeyKind) -> Result<Bool, Error> !Pki {
    let a = Pki.generate_key(kind)
    let b = Pki.generate_key(kind)
    Ok(crypto_pki::shared_secret(a, crypto_pki::public_key(b)?)? == crypto_pki::shared_secret(b, crypto_pki::public_key(a)?)?)
}

fn main() -> Result<(), Error> !Pki {
    let p384 = Pki.generate_key(KeyKind::P384)
    let length = Pki.sign(p384, Bytes.from_utf8("m"))?.len()
    println("${signs(KeyKind::Ed25519)?} ${signs(KeyKind::P256)?} ${signs(KeyKind::P384)?} ${agrees(KeyKind::X25519)?} ${agrees(KeyKind::P256)?} ${agrees(KeyKind::P384)?} ${length} ${crypto_pki::parse_private_key(p384.der)? == p384}")
    Ok(())
}
"#;

    assert_eq!(
        run_source(source),
        Ok("true true true true true true 96 true".to_string())
    );
}

#[test]
fn an_x25519_key_cannot_sign() {
    assert_eq!(
        keyed(
            r#"    match Pki.sign(Pki.generate_key(KeyKind::X25519), message) {
        Ok(_) => println("signed"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true an X25519 key agrees on secrets and cannot sign; sign with Ed25519"
    );
}

#[test]
fn keys_of_two_kinds_agree_on_nothing() {
    assert_eq!(
        keyed(
            r#"    let mine = Pki.generate_key(KeyKind::X25519)
    let theirs = crypto_pki::public_key(Pki.generate_key(KeyKind::P256))?
    match crypto_pki::shared_secret(mine, theirs) {
        Ok(_) => println("agreed"),
        Err(e) => println(e.message),
    }"#
        ),
        "keys of kind X25519 agree only with each other, found a key of kind P256"
    );
}

#[test]
fn bytes_that_hold_no_key_are_invalid() {
    assert_eq!(
        keyed(
            r#"    match crypto_pki::parse_private_key(message) {
        Ok(_) => println("parsed"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true the bytes are no private key in PKCS#8, SEC1 or PKCS#1 DER"
    );
}

#[test]
fn a_key_whose_bytes_hold_another_kind_is_invalid() {
    assert_eq!(
        keyed(
            r#"    let key = Pki.generate_key(KeyKind::Ed25519)
    match crypto_pki::public_key(PrivateKey { kind: KeyKind::P256, der: key.der }) {
        Ok(_) => println("derived"),
        Err(e) => println(e.message),
    }"#
        ),
        "the key is of kind P256 but its bytes hold a key of kind Ed25519"
    );
}

/// A 2048-bit RSA key OpenSSL made (`openssl genpkey -algorithm RSA`), in
/// PKCS#8 and in PKCS#1, and its public key.
const RSA_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC3zTRbSirMXxtc\n6LrLHjAmxRnys7wj+ES8soNQ/7CTZ8poxiGdTn0f4PJaOcL4AIoyCq4pQ/UZn0DZ\nyVr+s1GfcUAwAKgM9LzpVBBLvlqyHy/pgoiDH+jDypqe9StBo5fHc5/7awEYFnAS\nKaWJQD75c37wm0PcQWyHzujeqDTXZ4UtHyoXojz50Ben5yrDRaoNc0Zy0KZkiV8s\nxk4sTP9I2ilVaYKf/Nx/16beFIAWo8QqARUj1hJj1Lv0FFBk/wfNAAFp6N+dRRY7\nmI+6KASNx3IiFWxRRZuJGW1g1rpTmZ/q22lPILpWFmJh46AAjm5/31uE9/xUtUH3\nBRK9IGOPAgMBAAECggEAT+SjuHbBqbpBg54p67aAiamtQMD9q8jz3+3chK3PzBMW\neXp+DAmc++lkjvGCnRhm+Z+I2qkOdgeyQbhzlDjP5vVsSDFQ2uja4LVIrBPfCoPh\n6KdzvUN2gvyjPysklVCN3gWVacy2WgkOx+ZQbRt/BCE+8UkcMzZA/btjn70P0v0O\n7DCCSsZdWt+AcyQ6hU9EVk50vNv/G1FSC47lBeluZj2FOuFCsiHGGresHT+9bc+l\nowEf0Nm2CjgcA5xNx6SI2OXGjanYor4siUEgGr5ZI41+bQYmTdjqhezA3IwJjGXo\nvaKcWvV9iC8tOeaWMdFAuSM50yWR/UVPX1W9k7WIkQKBgQD6lMIFVfOLkLcguApb\nAaF9ZZ0GCATZAa2qusVYSiNPDAQUgj5L3jP4bQNcFddaIaMP6c/XAweR4BiQkcD+\nbXKK2hkk1g0CdiqTpFhEl4plxVKurvTomSzOLisLGXLZ491NyY8/H7lFZvhiZpOf\nBAhfoP8U8T9XHsc0s8JdF1mZ6QKBgQC7xr+hxBgIQSUDPiW2qT6lwyPSu8IkXTzf\ni8J/qsQAtModszMABC6icwX69I/WIi1vZh4l2w6oc5NsHePWpRy+rn2UgF9VoVTW\n3zNXNJEYE1FB/mU9og0GxZAruAK0SBeBkv4EjagQ0VjrzBSzYkY/qgI1kjU+IuTH\n6F6ayF+utwKBgQDt7tRwJpYT3rzUV4yVr2282QCJmpGn0L0rkR8T34m5ZCp3otgu\nR/ZHHJQFG0QZ9DiWQqg0fE7yx7vrgkqkDB6oE8GuRYWi4bs55+JcdxxV2FDTR5OL\nTO7Lc/ExH9/7Xy9izlGzWZcdfFG7dbUUV8rvqrqrEwvW2IXE2C9lH2fYCQKBgGFD\nDxuhULll1OAbHrnAbFy7+SA8dNEVImTAJZyvPRsIifBcU7xcbjNi1OQqLR7DUTl0\ncYU2NB94zhGgYdVabMsv4og6/iaCjElID3XKGqWXy+0c8h+8gnbRel3K0EvFU7eg\nBcciAL3FUgPBD6/i5XQwgThyZPWsaUhKykXuJ/F9AoGAUbOiKsecanalF5MC+7aE\nsMOaD9mPcL1rs0fFe1ho//eYlt++wqrgcglF7kFQOAxDk5W2fyjIVpLcGqpVLSRW\ng1aKXMpT8gFUY3SVsAurTwMueNY8xI4BVPUDdap/tjgt8IToejMoXjNCGiQ5wbMy\nrtRrPbnuldqdA7cfRUM7SJQ=\n-----END PRIVATE KEY-----";
const RSA_PKCS1_PEM: &str = "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAt800W0oqzF8bXOi6yx4wJsUZ8rO8I/hEvLKDUP+wk2fKaMYh\nnU59H+DyWjnC+ACKMgquKUP1GZ9A2cla/rNRn3FAMACoDPS86VQQS75ash8v6YKI\ngx/ow8qanvUrQaOXx3Of+2sBGBZwEimliUA++XN+8JtD3EFsh87o3qg012eFLR8q\nF6I8+dAXp+cqw0WqDXNGctCmZIlfLMZOLEz/SNopVWmCn/zcf9em3hSAFqPEKgEV\nI9YSY9S79BRQZP8HzQABaejfnUUWO5iPuigEjcdyIhVsUUWbiRltYNa6U5mf6ttp\nTyC6VhZiYeOgAI5uf99bhPf8VLVB9wUSvSBjjwIDAQABAoIBAE/ko7h2wam6QYOe\nKeu2gImprUDA/avI89/t3IStz8wTFnl6fgwJnPvpZI7xgp0YZvmfiNqpDnYHskG4\nc5Q4z+b1bEgxUNro2uC1SKwT3wqD4einc71DdoL8oz8rJJVQjd4FlWnMtloJDsfm\nUG0bfwQhPvFJHDM2QP27Y5+9D9L9DuwwgkrGXVrfgHMkOoVPRFZOdLzb/xtRUguO\n5QXpbmY9hTrhQrIhxhq3rB0/vW3PpaMBH9DZtgo4HAOcTcekiNjlxo2p2KK+LIlB\nIBq+WSONfm0GJk3Y6oXswNyMCYxl6L2inFr1fYgvLTnmljHRQLkjOdMlkf1FT19V\nvZO1iJECgYEA+pTCBVXzi5C3ILgKWwGhfWWdBggE2QGtqrrFWEojTwwEFII+S94z\n+G0DXBXXWiGjD+nP1wMHkeAYkJHA/m1yitoZJNYNAnYqk6RYRJeKZcVSrq706Jks\nzi4rCxly2ePdTcmPPx+5RWb4YmaTnwQIX6D/FPE/Vx7HNLPCXRdZmekCgYEAu8a/\nocQYCEElAz4ltqk+pcMj0rvCJF0834vCf6rEALTKHbMzAAQuonMF+vSP1iItb2Ye\nJdsOqHOTbB3j1qUcvq59lIBfVaFU1t8zVzSRGBNRQf5lPaINBsWQK7gCtEgXgZL+\nBI2oENFY68wUs2JGP6oCNZI1PiLkx+hemshfrrcCgYEA7e7UcCaWE9681FeMla9t\nvNkAiZqRp9C9K5EfE9+JuWQqd6LYLkf2RxyUBRtEGfQ4lkKoNHxO8se764JKpAwe\nqBPBrkWFouG7OefiXHccVdhQ00eTi0zuy3PxMR/f+18vYs5Rs1mXHXxRu3W1FFfK\n76q6qxML1tiFxNgvZR9n2AkCgYBhQw8boVC5ZdTgGx65wGxcu/kgPHTRFSJkwCWc\nrz0bCInwXFO8XG4zYtTkKi0ew1E5dHGFNjQfeM4RoGHVWmzLL+KIOv4mgoxJSA91\nyhqll8vtHPIfvIJ20XpdytBLxVO3oAXHIgC9xVIDwQ+v4uV0MIE4cmT1rGlISspF\n7ifxfQKBgFGzoirHnGp2pReTAvu2hLDDmg/Zj3C9a7NHxXtYaP/3mJbfvsKq4HIJ\nRe5BUDgMQ5OVtn8oyFaS3BqqVS0kVoNWilzKU/IBVGN0lbALq08DLnjWPMSOAVT1\nA3Wqf7Y4LfCE6HozKF4zQhokOcGzMq7Uaz257pXanQO3H0VDO0iU\n-----END RSA PRIVATE KEY-----";
const RSA_PUBLIC_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAt800W0oqzF8bXOi6yx4w\nJsUZ8rO8I/hEvLKDUP+wk2fKaMYhnU59H+DyWjnC+ACKMgquKUP1GZ9A2cla/rNR\nn3FAMACoDPS86VQQS75ash8v6YKIgx/ow8qanvUrQaOXx3Of+2sBGBZwEimliUA+\n+XN+8JtD3EFsh87o3qg012eFLR8qF6I8+dAXp+cqw0WqDXNGctCmZIlfLMZOLEz/\nSNopVWmCn/zcf9em3hSAFqPEKgEVI9YSY9S79BRQZP8HzQABaejfnUUWO5iPuigE\njcdyIhVsUUWbiRltYNa6U5mf6ttpTyC6VhZiYeOgAI5uf99bhPf8VLVB9wUSvSBj\njwIDAQAB\n-----END PUBLIC KEY-----";
/// What OpenSSL made of "sample" with that key: `openssl dgst -sha256 -sign`
/// with PKCS #1 v1.5 and with PSS (salt as long as the key allows), and
/// `openssl pkeyutl -encrypt` with OAEP and SHA-256.
const RSA_PKCS1V15_SIGNATURE: &str = "lDF3fy+KSsKgQA283xvMnatHu0Fx4liRuScDQT0RO0dlG9S0enfSqEFJ3oAt5EK7eciLj2BsuYa/+gRDo2Tpp65yz8I/1smVZ18VyciraUQMY4byntt+17hbmUN64wMlvK+FUTMIxiSBLEZvn6s6naKiKw54ItCas/K4xHCVyTVRoEjzNSkF6679ag4+HKbiEVAKJ3/4oDcMJSQ3Hapf5mR0JrwD3LA4VfunJU112Tp4A33CAAh6Qe0Lt4uqc0LLahMZLWcuUCdnZm2KnWdnFLItu5Q9lpWDFp5lReLQuOlGbi74owheZsZTtoxg9RVZCQQKJ30+tfiLPz2F4BW0ag==";
const RSA_PSS_SIGNATURE: &str = "iVK/EmLazQib1Q5K34TJfCGqBujZhq0PItJxYtwh2tgAPTfoawF8XxQlq1OmFVBTFyBIBZwaAmc8mM8KZnHQsjcew+xj3d7zHV967q31vM7uQ8aPaW2A0VE5R3a7RLTJ/hlnSS1ooDeFu7EH3LLONuvrFLC7vj0NZsWHFaGWLW1zXhOanDFGadYIuKq1emjP4AUw6zMwuRSetrhWC0W3S7XWE9+lzh09WgkjMluSiZAPHac2ybpAlUrJRewVCjiQl19+knvFC/CJeyl3V5ISyZAFfwczjIp0gSke/TK1gXqWPla8xLZFUXPQMs/X0Ds32q9g5VMpSu3W3EEsqPY45w==";
const RSA_OAEP_CIPHERTEXT: &str = "h7eMsiZMU6B8bXNrLOi+O8q/EKOHPm1KjtbYr72j+Wcsp9gMqMsEHkLOFqKdTauHReDv1aadLu55KEJs35N9mp38BdTbidJ+egWWLJey9cVNWq056cmDB2xUTp3jJHiO9gb9u9LRdg5SWwSsmyoFWQ3/Y0I1Re5ek1hL1AX9Ao3Jn3MHZ9+sdMsbYhUhz6QOOoo3DKNdvt0yzBNQvXZWLykAc3gXe4aAgW3m43X6LfCSL1OJSMZZfoWncwlfgRFsf/t9FCpm3JLYPo+oBKwHoKIsxPVHBDYdIXUE35txUAsI6OfmtOYlaDu824XUWRhvCBaGqDbzw/ujAq4yZXGqog==";

fn rsa(body: &str) -> String {
    let source = format!(
        "use crypto_pki::{{Pki, KeyKind, PrivateKey, PublicKey, RsaPadding, Hash, Error}}\nuse std/errors::{{ErrorKind}}\nuse std/encoding\n\nfn block(pem: String) -> Bytes {{\n    match encoding::parse_pem(pem) {{\n        Ok(blocks) => (blocks[0]?.data) ?? Bytes.from_utf8(\"\"),\n        Err(_) => Bytes.from_utf8(\"\"),\n    }}\n}}\n\nfn base64(text: String) -> Bytes {{\n    Bytes.from_base64(text) ?? Bytes.from_utf8(\"\")\n}}\n\nfn main() -> Result<(), Error> !Pki {{\n    let key = crypto_pki::parse_private_key(block(\"{}\"))?\n    let legacy = crypto_pki::parse_private_key(block(\"{}\"))?\n    let public = crypto_pki::parse_public_key(block(\"{}\"))?\n    let message = Bytes.from_utf8(\"sample\")\n{body}\n    Ok(())\n}}\n",
        RSA_PEM.replace('\n', "\\n"),
        RSA_PKCS1_PEM.replace('\n', "\\n"),
        RSA_PUBLIC_PEM.replace('\n', "\\n"),
    );
    run_source(&source).unwrap_or_else(|error| error)
}

#[test]
fn rsa_keys_from_openssl_read_in_pkcs8_and_pkcs1() {
    assert_eq!(
        rsa(
            r#"    println("${key.kind == KeyKind::Rsa} ${legacy == key} ${crypto_pki::public_key(key)? == public}")"#
        ),
        "true true true"
    );
}

#[test]
fn rsa_pkcs1v15_signs_as_openssl_does() {
    assert_eq!(
        rsa(&format!(
            "    let signature = Pki.sign(key, message, Hash::Sha256, RsaPadding::Pkcs1v15)?\n    let theirs = base64(\"{RSA_PKCS1V15_SIGNATURE}\")\n    println(\"${{signature == theirs}} ${{crypto_pki::verify(public, message, signature, Hash::Sha256, RsaPadding::Pkcs1v15)}}\")"
        )),
        "true true"
    );
}

#[test]
fn rsa_pss_signatures_of_openssl_and_of_sign_verify() {
    assert_eq!(
        rsa(&format!(
            "    let ours = Pki.sign(key, message)?\n    let theirs = base64(\"{RSA_PSS_SIGNATURE}\")\n    let other = Bytes.from_utf8(\"other\")\n    println(\"${{crypto_pki::verify(public, message, ours)}} ${{crypto_pki::verify(public, message, theirs)}} ${{crypto_pki::verify(public, other, theirs)}} ${{crypto_pki::verify(public, message, theirs, Hash::Sha256, RsaPadding::Pkcs1v15)}}\")"
        )),
        "true true false false"
    );
}

#[test]
fn rsa_oaep_decrypts_what_openssl_encrypted() {
    assert_eq!(
        rsa(&format!(
            "    println(crypto_pki::decrypt(key, base64(\"{RSA_OAEP_CIPHERTEXT}\"))?.to_utf8())"
        )),
        "sample"
    );
}

#[test]
fn rsa_oaep_with_another_hash_is_invalid() {
    assert_eq!(
        rsa(
            r#"    let ciphertext = Pki.encrypt(public, message, Hash::Sha512)?
    let back = crypto_pki::decrypt(key, ciphertext, Hash::Sha512)?.to_utf8()
    match crypto_pki::decrypt(key, ciphertext) {
        Ok(_) => println("decrypted"),
        Err(e) => println("${back} ${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "sample true the bytes were not encrypted for this key with this hash"
    );
}

#[test]
fn rsa_with_a_sha3_hash_is_invalid() {
    assert_eq!(
        rsa(r#"    match Pki.sign(key, message, Hash::Sha3_256) {
        Ok(_) => println("signed"),
        Err(e) => println(e.message),
    }"#),
        "RSA works with SHA-1 and SHA-2 (`Hash::Sha1` to `Hash::Sha512`), found `Hash::Sha3_256`"
    );
}

#[test]
fn a_generated_rsa_key_signs_and_encrypts() {
    assert_eq!(
        rsa(r#"    let fresh = Pki.generate_key(KeyKind::Rsa)
    let fresh_public = crypto_pki::public_key(fresh)?
    let signature = Pki.sign(fresh, message, Hash::Sha384)?
    let ciphertext = Pki.encrypt(fresh_public, message)?
    println("${signature.len()} ${crypto_pki::verify(fresh_public, message, signature, Hash::Sha384)} ${crypto_pki::decrypt(fresh, ciphertext)?.to_utf8()}")"#),
        "256 true sample"
    );
}

#[test]
fn an_rsa_key_of_fewer_than_2048_bits_is_a_compile_error() {
    assert_eq!(
        only("use crypto_pki::{Pki, KeyKind, PrivateKey}\n\npub fn weak() -> PrivateKey !Pki {\n    Pki.generate_key(KeyKind::Rsa, 1024)\n}\n").1,
        "an RSA key has 2048 to 16384 bits; 2048 and 3072 are usual"
    );
}

#[test]
fn only_rsa_encrypts() {
    assert_eq!(
        rsa(
            r#"    match Pki.encrypt(crypto_pki::public_key(Pki.generate_key(KeyKind::P256))?, message) {
        Ok(_) => println("encrypted"),
        Err(e) => println(e.message),
    }"#
        ),
        "only an RSA key encrypts, found a key of kind P256; seal with a shared secret instead"
    );
}

/// OpenSSL made a P-256 CA.
const ROOT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBrzCCAVWgAwIBAgIUDXP/a8u9HuElVT+ef6bSOy1VUEEwCgYIKoZIzj0EAwIw\nLDEYMBYGA1UEAwwPRXhhbXBsZSBSb290IENBMRAwDgYDVQQKDAdFeGFtcGxlMCAX\nDTI2MTIxMDE2NDkxOVoYDzIxMjYxMTE2MTY0OTE5WjAsMRgwFgYDVQQDDA9FeGFt\ncGxlIFJvb3QgQ0ExEDAOBgNVBAoMB0V4YW1wbGUwWTATBgcqhkjOPQIBBggqhkjO\nPQMBBwNCAASggWjM+veY4EQHHbODSV/fBd+bnuLuNGsQeq1KMokUlXlIiZjcjw6A\nMy9VfgfjgVrzxgswkz0vLaOe9V/SqcBUo1MwUTAdBgNVHQ4EFgQU9wsQC3uycaHG\njsxcAMjSJ2y35fUwHwYDVR0jBBgwFoAU9wsQC3uycaHGjsxcAMjSJ2y35fUwDwYD\nVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNIADBFAiEAqAyqwaKMfc829OGAdjVN\nAfo/MYrhXwC8rTuQMo41+3wCIHTrcypM+qesyo8VjTZdOhGQmFCm8hWBnENAWPjk\nADmp\n-----END CERTIFICATE-----";
/// OpenSSL made an RSA leaf the P-256 CA issued with ECDSA and SHA-256.
const LEAF_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIICqzCCAlGgAwIBAgIDChssMAoGCCqGSM49BAMCMCwxGDAWBgNVBAMMD0V4YW1w\nbGUgUm9vdCBDQTEQMA4GA1UECgwHRXhhbXBsZTAgFw0yNjEyMTAxNjQ5MTlaGA8y\nMTI2MTExNjE2NDkxOVowGjEYMBYGA1UEAwwPd3d3LmV4YW1wbGUuY29tMIIBIjAN\nBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEApT1lMNcYj7i1/qbddNi7WICtdPY/\nJTgsiwtHV0OFO/EK7sPk1kLDioEnKBnOohHIIdm8m7CQqXXFKr2LSBXr9UDWykvy\nr8neNIOOc/hkGG6y3/MKE/K9F7Q0czkH/rBpVK1/WOjEzLpgcETXO3cWeaTp2Bvt\nkwSyZa620KhBXQkXe7kAYitZN7UKAoI2WcRKWGTFl0cFxemV6mG9HGdXhow78YpF\n41SFj8S8nWykZnHdDwzA64sgsYddjeIhzJMNF1fl42gNnyIlLg9MyIaeiDUmk3Zv\nc7Z4K6Bkqu8mhWejSxH7B+XlmcXWF2OYqXje9B0SnDzWD5l0r9aMmQf9HQIDAQAB\no4GmMIGjMFYGA1UdEQRPME2CD3d3dy5leGFtcGxlLmNvbYILZXhhbXBsZS5jb22H\nBMAAAgeBEWFkbWluQGV4YW1wbGUuY29thhRodHRwczovL2V4YW1wbGUuY29tLzAJ\nBgNVHRMEAjAAMB0GA1UdDgQWBBSlRtcMkm0lSR8YdGY9DZa66IwiqjAfBgNVHSME\nGDAWgBT3CxALe7JxocaOzFwAyNInbLfl9TAKBggqhkjOPQQDAgNIADBFAiEA7kjf\n/HEWxDdYiJIyidynJsBVjzgrmn30wHQKbQwplWECIEwvv82znqePx+CmHp4ibaba\ndWFUgmwQxX4AoiYQpMci\n-----END CERTIFICATE-----";
/// OpenSSL made a self-signed Ed25519 CA.
const ED25519_ROOT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBOjCB7aADAgECAhR+1U56pEzt7tbkzO16CS4A3HIWODAFBgMrZXAwEjEQMA4G\nA1UEAwwHRWQgUm9vdDAgFw0yNjEyMTAxNjQ5MjdaGA8yMTI2MTExNjE2NDkyN1ow\nEjEQMA4GA1UEAwwHRWQgUm9vdDAqMAUGAytlcAMhAM7KDf6/N32chrPLpt623D5Z\n/F2AHfG54QdMCM8KdunOo1MwUTAdBgNVHQ4EFgQUKwY9OSmMMAa0sOExDUXEqTry\nQCAwHwYDVR0jBBgwFoAUKwY9OSmMMAa0sOExDUXEqTryQCAwDwYDVR0TAQH/BAUw\nAwEB/zAFBgMrZXADQQDu1Tu6H+8FghpDVSBy+C0KInHM/tdVl2IWUEYwItKO4nd5\nvbrewFkLI9Fj1CPVNKl0Rd5Gsof596hGaodkshYM\n-----END CERTIFICATE-----";
/// OpenSSL made a self-signed RSA CA (PKCS #1 v1.5, SHA-256).
const RSA_ROOT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIDCTCCAfGgAwIBAgIUZS1458xJuTHeWNi1N8j/KsA/d18wDQYJKoZIhvcNAQEL\nBQAwEzERMA8GA1UEAwwIUlNBIFJvb3QwIBcNMjYxMjEwMTY0OTI3WhgPMjEyNjEx\nMTYxNjQ5MjdaMBMxETAPBgNVBAMMCFJTQSBSb290MIIBIjANBgkqhkiG9w0BAQEF\nAAOCAQ8AMIIBCgKCAQEA6B8SjAAPKFz2J95QFOdnaP4bPJxzw6XwVE5BDLLP1q3o\n0PPEDIpJqc3+76N7G/s9ZmCl49vVh+SbaoQju8b90jW9DLtKI2UG2gzw0zCXlnf0\n7tA2NWmn79qwNKCpTkjk6rdahRY7srUqv2ROFvE1vzA4HM37PmjN0waPnkiZ+Dx1\noM4sz+IK0dQXx+M4knQqWQ/F3dSbWIo92YWSrsFzsTLmWyo4LKnMmfJzwltFQjEo\nwoe0YJrMtRK4qWVUB1P3cRfQxoYrYMRaxiAukURq3CpzzhvyeZ9wwlhVDFdx3DIS\nfqpXuIxa/wVznZ3Y6ol4REj8gJ/LBJluQMPtglCxwQIDAQABo1MwUTAdBgNVHQ4E\nFgQUxcswEM311Hv+2k8gO1UqUyE/yaAwHwYDVR0jBBgwFoAUxcswEM311Hv+2k8g\nO1UqUyE/yaAwDwYDVR0TAQH/BAUwAwEB/zANBgkqhkiG9w0BAQsFAAOCAQEAfgMw\n/HzwGAZhiCeclEaeNlytNaeWhd+hfwdqig0MR6c8uLuhhQCg4omW/y3alvY3gVHQ\nMww/Vdojq2XuodddZiJ8VRCxESr662aerkc0eEyl/qnGvLaja9EyGB99eNXyHAFA\nSihFiKiNG20Aj4tFGBW3O+7EvqoJd/ZbmdNFCu5Kk6UIAtNZrp/8r8x9KHnGpOJ4\nlCeFRslsF0kKgmRT1/17myCFBIie5lO4p+CcOCaORmcHpebjIM8u3yS+Zymo1x7l\nfDY2mO12JLHW535LFjx6JS/479Y5bJrrBPsHNkn6/rIUuDYSJU3HBQJVL3zuqDmf\n4kk84HIvyDvCwlc3/g==\n-----END CERTIFICATE-----";

fn certificates(body: &str) -> String {
    let pem = |text: &str| text.replace('\n', "\\n");
    let source = format!(
        "use crypto_pki::{{Certificate, KeyKind, Error}}\nuse std/errors::{{ErrorKind}}\nuse std/encoding\nuse std/text\n\nfn read(pem: String) -> Result<Certificate, Error> {{\n    match encoding::parse_pem(pem)?[0] {{\n        Some(block) => crypto_pki::parse_certificate(block.data),\n        None => Err(Error {{ message: \"no PEM block\" }}),\n    }}\n}}\n\nfn main() -> Result<(), Error> {{\n    let root = read(\"{}\")?\n    let leaf = read(\"{}\")?\n    let ed_root = read(\"{}\")?\n    let rsa_root = read(\"{}\")?\n{body}\n    Ok(())\n}}\n",
        pem(ROOT_PEM),
        pem(LEAF_PEM),
        pem(ED25519_ROOT_PEM),
        pem(RSA_ROOT_PEM),
    );
    run_source(&source).unwrap_or_else(|error| error)
}

#[test]
fn a_certificate_reads_with_its_names_dates_and_key() {
    assert_eq!(
        certificates(
            r#"    println("${leaf.subject} | ${leaf.issuer} | ${leaf.serial} | ${leaf.not_before < leaf.not_after} | ${leaf.dns_names} ${leaf.ip_addresses} ${leaf.email_addresses} ${leaf.uris} | ${leaf.is_ca} ${root.is_ca} | ${(leaf.public_key?.kind) == Some(KeyKind::Rsa)} ${(root.public_key?.kind) == Some(KeyKind::P256)}")"#
        ),
        r#"CN=www.example.com | O=Example,CN=Example Root CA | 0a1b2c | true | ["www.example.com", "example.com"] ["192.0.2.7"] ["admin@example.com"] ["https://example.com/"] | false true | true true"#
    );
}

#[test]
fn issued_by_checks_the_signature_of_each_kind_of_ca() {
    assert_eq!(
        certificates(
            r#"    println("${crypto_pki::issued_by(leaf, root)} ${crypto_pki::issued_by(root, root)} ${crypto_pki::issued_by(ed_root, ed_root)} ${crypto_pki::issued_by(rsa_root, rsa_root)} ${crypto_pki::issued_by(leaf, rsa_root)} ${crypto_pki::issued_by(root, leaf)}")"#
        ),
        "true true true true false false"
    );
}

#[test]
fn a_changed_certificate_is_not_issued_by_its_ca() {
    assert_eq!(
        certificates(
            r#"    let bytes = leaf.der.to_hex()
    let flipped = if bytes.slice(400, 401) == "0" { "1" } else { "0" }
    let changed = Bytes.from_hex("${bytes.slice(0, 400)}${flipped}${bytes.slice(401)}") ?? leaf.der
    match crypto_pki::parse_certificate(changed) {
        Ok(forged) => println("${crypto_pki::issued_by(forged, root)}"),
        Err(_) => println("unreadable"),
    }"#
        ),
        "false"
    );
}

#[test]
fn bytes_that_hold_no_certificate_are_invalid() {
    assert_eq!(
        certificates(
            r#"    match crypto_pki::parse_certificate(Bytes.from_utf8("not a certificate")) {
        Ok(_) => println("parsed"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#
        ),
        "true"
    );
}

/// OpenSSL made a P-256 root CA for a chain of three.
const CHAIN_ROOT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBljCCAT2gAwIBAgIUHke+o4v9+T3rLBbP4z1ntXl3H7EwCgYIKoZIzj0EAwIw\nGDEWMBQGA1UEAwwNQ2hhaW4gUm9vdCBDQTAgFw0yNjEyMTExMzU2NDNaGA8yMTI2\nMTExNzEzNTY0M1owGDEWMBQGA1UEAwwNQ2hhaW4gUm9vdCBDQTBZMBMGByqGSM49\nAgEGCCqGSM49AwEHA0IABJqwadoivY1ef6XewNcCIusLWjDx2XYFRTuWFjne+UxB\nUOccs8EAyXyF96T8rmx//N9fn+xworj56c1mqn5oVyujYzBhMB0GA1UdDgQWBBSQ\nZJaL5pBhnCEZUvm60LYGGw0sZjAfBgNVHSMEGDAWgBSQZJaL5pBhnCEZUvm60LYG\nGw0sZjAPBgNVHRMBAf8EBTADAQH/MA4GA1UdDwEB/wQEAwIBBjAKBggqhkjOPQQD\nAgNHADBEAiBhPp8T3MUwE6RsYyH/MPXC0qIM3ysphMafV6t+YdG2bgIgEczJ7sKu\nXFh/lCbwGklFv1ErvMxZ4nCBBCLWgtRoLg8=\n-----END CERTIFICATE-----";
/// OpenSSL made a P-256 intermediate CA the chain root issued.
const CHAIN_INTERMEDIATE_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBjjCCATOgAwIBAgICEAEwCgYIKoZIzj0EAwIwGDEWMBQGA1UEAwwNQ2hhaW4g\nUm9vdCBDQTAgFw0yNjEyMTExMzU2NDNaGA8yMTI2MTExNzEzNTY0M1owIDEeMBwG\nA1UEAwwVQ2hhaW4gSW50ZXJtZWRpYXRlIENBMFkwEwYHKoZIzj0CAQYIKoZIzj0D\nAQcDQgAEi4oLnhcyiLEJ4uATMHZH5G9+s4qzROsQm3jAdsbj9KCNLJTFEcxDlwxI\nhax8PW/NPLbn/YZp8z6ihD/B0V4UsqNjMGEwDwYDVR0TAQH/BAUwAwEB/zAOBgNV\nHQ8BAf8EBAMCAQYwHQYDVR0OBBYEFItiqYb0BX0UR/6x0Zjx5q+qK4AcMB8GA1Ud\nIwQYMBaAFJBklovmkGGcIRlS+brQtgYbDSxmMAoGCCqGSM49BAMCA0kAMEYCIQDw\ncGiCjHMKqZFSura+FkOUjbbFgbWVj9o83VrVzlKXRAIhAKk7VzZIsquzVFjvkcA2\n/6hmH4w2G/IHhycaKItaC44L\n-----END CERTIFICATE-----";
/// OpenSSL made a server certificate for `api.example.com` the intermediate issued.
const CHAIN_LEAF_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBqzCCAVCgAwIBAgICIAIwCgYIKoZIzj0EAwIwIDEeMBwGA1UEAwwVQ2hhaW4g\nSW50ZXJtZWRpYXRlIENBMCAXDTI2MTIxMTEzNTY0M1oYDzIxMjYxMTE3MTM1NjQz\nWjAaMRgwFgYDVQQDDA9hcGkuZXhhbXBsZS5jb20wWTATBgcqhkjOPQIBBggqhkjO\nPQMBBwNCAATNDUWFx6U8CaRkb/7cqIdOXIywFZCrC+OQlTJLY7CouaSr8PjXHVV7\ni7Xz5SCzTXNuUiq93ElEKkW3o3DutC61o34wfDAJBgNVHRMEAjAAMBoGA1UdEQQT\nMBGCD2FwaS5leGFtcGxlLmNvbTATBgNVHSUEDDAKBggrBgEFBQcDATAdBgNVHQ4E\nFgQU3rCZU6N9BfdcYh8mONMiqSKp7JEwHwYDVR0jBBgwFoAUi2KphvQFfRRH/rHR\nmPHmr6orgBwwCgYIKoZIzj0EAwIDSQAwRgIhAKSw/4wcTgOAy1e6kfQe6w0YZysw\ncaCcOy76ouFxW/17AiEA97kRdP9cUJr3ZdxD5H91UCCXohwNR5c++/lPFuEsqkg=\n-----END CERTIFICATE-----";

fn chains(body: &str) -> String {
    certificates(&format!(
        "    let chain_root = read(\"{}\")?\n    let intermediate = read(\"{}\")?\n    let server = read(\"{}\")?\n    let at = DateTime.parse(\"2030-01-01T00:00:00Z\") ?? server.not_before\n{body}",
        CHAIN_ROOT_PEM.replace('\n', "\\n"),
        CHAIN_INTERMEDIATE_PEM.replace('\n', "\\n"),
        CHAIN_LEAF_PEM.replace('\n', "\\n"),
    ))
}

fn verified(call: &str) -> String {
    chains(&format!(
        "    match {call} {{\n        Ok(_) => println(\"ok\"),\n        Err(e) => println(\"${{e.kind == ErrorKind::Invalid}} ${{e.message}}\"),\n    }}"
    ))
}

#[test]
fn a_chain_through_an_intermediate_to_a_root_holds_for_its_host() {
    assert_eq!(
        verified(
            r#"crypto_pki::verify_chain(server, [intermediate], [chain_root], at, Some("api.example.com"))"#
        ),
        "ok"
    );
}

#[test]
fn a_leaf_a_root_issued_holds_without_intermediates() {
    assert_eq!(
        verified(r#"crypto_pki::verify_chain(leaf, [], [rsa_root, root], at)"#),
        "ok"
    );
}

#[test]
fn a_chain_holds_for_an_ip_address_among_its_alternative_names() {
    assert_eq!(
        verified(r#"crypto_pki::verify_chain(leaf, [], [root], at, Some("192.0.2.7"))"#),
        "ok"
    );
}

#[test]
fn a_chain_without_its_intermediate_reaches_no_root() {
    assert_eq!(
        verified("crypto_pki::verify_chain(server, [], [chain_root], at)"),
        "true no chain leads from the certificate to one of `roots`"
    );
}

#[test]
fn a_chain_is_not_valid_for_another_host() {
    assert_eq!(
        verified(
            r#"crypto_pki::verify_chain(server, [intermediate], [chain_root], at, Some("www.example.com"))"#
        ),
        "true the certificate is not valid for `www.example.com`"
    );
}

#[test]
fn a_chain_after_its_dates_has_expired() {
    assert_eq!(
        verified(
            r#"crypto_pki::verify_chain(server, [intermediate], [chain_root], DateTime.parse("2200-01-01T00:00:00Z") ?? at)"#
        ),
        "true a certificate of the chain has expired at `at`"
    );
}

#[test]
fn a_ca_is_no_leaf_of_a_chain() {
    assert_eq!(
        verified("crypto_pki::verify_chain(intermediate, [], [chain_root], at)"),
        "true `leaf` is a CA, not the certificate of a server"
    );
}

#[test]
fn the_system_roots_are_more_than_a_hundred_cas() {
    assert_eq!(
        certificates(
            "    let roots = crypto_pki::system_roots()\n    var cas = 0\n    for r in roots {\n        if r.is_ca { cas += 1 }\n    }\n    println(\"${roots.len() > 100} ${cas == roots.len()}\")"
        ),
        "true true"
    );
}

#[test]
fn the_system_roots_hold_isrg_root_x1() {
    assert_eq!(
        certificates(
            "    for r in crypto_pki::system_roots() {\n        if r.subject.starts_with(\"CN=ISRG Root X1,\") { println(r.subject) }\n    }"
        ),
        "CN=ISRG Root X1,O=Internet Security Research Group,C=US"
    );
}

#[test]
fn a_chain_under_a_private_root_reaches_none_of_the_system_roots() {
    assert_eq!(
        verified(
            "crypto_pki::verify_chain(server, [intermediate], crypto_pki::system_roots(), at)"
        ),
        "true no chain leads from the certificate to one of `roots`"
    );
}

#[test]
fn hkdf_asked_for_any_length_answers_without_running_out_of_memory() {
    assert_eq!(
        printed(
            r#"    match crypto_pki::hkdf(abc, abc, abc, 9223372036854775807) {
        Ok(_) => println("derived"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true HKDF makes at most 8160 bytes with this hash, asked for 9223372036854775807"
    );
}

#[test]
fn shake_and_pbkdf2_past_their_bounds_are_compile_errors() {
    let shake = only("use crypto_pki\n\npub fn many() -> Bytes {\n    crypto_pki::shake(Bytes.from_utf8(\"a\"), 9223372036854775807)\n}\n").1;
    let pbkdf2 = only("use crypto_pki\n\npub fn many() -> Bytes {\n    crypto_pki::pbkdf2(Bytes.from_utf8(\"a\"), Bytes.from_utf8(\"b\"), 1, 2000000)\n}\n").1;

    assert_eq!(
        (shake.as_str(), pbkdf2.as_str()),
        (
            "`length` is the number of bytes to make, from 0 up to 1073741824 (1 GiB)",
            "`length` is the number of bytes to derive, from 0 up to 1048576 (1 MiB)"
        )
    );
}

#[test]
fn open_reads_the_rfc_8439_chacha20_poly1305_vector() {
    // RFC 8439, section 2.8.2: nonce, ciphertext and tag side by side.
    assert_eq!(
        printed(
            r#"    let key = Bytes.from_hex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f") ?? abc
    let associated = Bytes.from_hex("50515253c0c1c2c3c4c5c6c7") ?? abc
    let sealed = Bytes.from_hex("070000004041424344454647d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691") ?? abc
    println(crypto_pki::open(key, sealed, associated, Cipher::ChaCha20Poly1305)?.to_utf8())"#
        ),
        "Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."
    );
}

#[test]
fn ecdsa_on_p384_signs_the_rfc_6979_vector() {
    // RFC 6979, A.2.6: P-384, SHA-384, the message "sample".
    assert_eq!(
        keyed(
            r#"    let key = crypto_pki::parse_private_key(hex("303e02010104306b9d3dad2e1b8c1c05b19875b6659f4de23c3b667bf297ba9aa47740787137d896d5724e4c70a825f872c9ea60d2edf5a00706052b81040022"))?
    println(Pki.sign(key, message)?.to_hex())"#
        ),
        "94edbb92a5ecb8aad4736e56c691916b3f88140666ce9fa73d64c4ea95ad133c81a648152e44acf96e36dd1e80fabe4699ef4aeb15f178cea1fe40db2603138f130e740a19624526203b6351d0a3a94fa329c145786e679e7b82c71a38628ac8"
    );
}

#[test]
fn verify_reads_an_ecdsa_signature_in_asn1_from_openssl() {
    // `openssl dgst -sha256 -sign` with a P-256 key gives ASN.1 DER.
    assert_eq!(
        keyed(
            r#"    let public = crypto_pki::parse_public_key(Bytes.from_base64("MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEoIFozPr3mOBEBx2zg0lf3wXfm57i7jRrEHqtSjKJFJV5SImY3I8OgDMvVX4H44Fa88YLMJM9Ly2jnvVf0qnAVA==") ?? message)?
    let signature = Bytes.from_base64("MEUCIQD4afXt6xbmg7CkVpYrSwDL+Bm8eaTfBT1u12TKZ9AOVAIgGwo/YZPHqO0LXRmAxhYv69jsPVpQBkS13U3+ApbZMqY=") ?? message
    println("${crypto_pki::verify(public, message, signature)} ${crypto_pki::verify(public, Bytes.from_utf8("other"), signature)}")"#
        ),
        "true false"
    );
}

#[test]
fn bytes_that_hold_no_public_key_are_invalid() {
    assert_eq!(
        keyed(
            r#"    match crypto_pki::parse_public_key(message) {
        Ok(_) => println("parsed"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true the bytes are no public key in SubjectPublicKeyInfo or PKCS#1 DER"
    );
}

fn kem(body: &str) -> String {
    run_source(&format!(
        "use crypto_pki::{{Pki, MlKem, MlKemKey, Error}}\nuse std/errors::{{ErrorKind}}\n\nfn main() -> Result<(), Error> !Pki {{\n{body}\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn both_sides_of_ml_kem_share_the_key_with_the_sizes_of_fips_203() {
    assert_eq!(
        kem(r#"    for params in [MlKem::MlKem768, MlKem::MlKem1024] {
        let key = Pki.mlkem_generate(params)
        let encapsulation_key = crypto_pki::mlkem_encapsulation_key(key)?
        let sent = Pki.mlkem_encapsulate(encapsulation_key)?
        let received = crypto_pki::mlkem_decapsulate(key, sent.ciphertext)?
        println("${key.seed.len()} ${encapsulation_key.len()} ${sent.ciphertext.len()} ${sent.shared_key.len()} ${received == sent.shared_key}")
    }"#),
        "64 1184 1088 32 true\n64 1568 1568 32 true"
    );
}

#[test]
fn ml_kem_768_is_the_default_and_a_stored_seed_is_the_same_key() {
    assert_eq!(
        kem(r#"    let key = Pki.mlkem_generate()
    let stored = MlKemKey { params: MlKem::MlKem768, seed: Bytes.from_hex(key.seed.to_hex()) ?? Bytes.from_utf8("") }
    println("${key.params == MlKem::MlKem768} ${crypto_pki::mlkem_encapsulation_key(stored)? == crypto_pki::mlkem_encapsulation_key(key)?}")"#),
        "true true"
    );
}

#[test]
fn a_ciphertext_for_another_key_gives_another_key_and_no_error() {
    assert_eq!(
        kem(r#"    let mine = Pki.mlkem_generate()
    let theirs = Pki.mlkem_generate()
    let sent = Pki.mlkem_encapsulate(crypto_pki::mlkem_encapsulation_key(theirs)?)?
    println("${crypto_pki::mlkem_decapsulate(mine, sent.ciphertext)? == sent.shared_key}")"#),
        "false"
    );
}

#[test]
fn ml_kem_refuses_bytes_of_the_wrong_length_as_invalid() {
    assert_eq!(
        kem(r#"    let key = Pki.mlkem_generate(MlKem::MlKem1024)
    let short = MlKemKey { params: MlKem::MlKem768, seed: Bytes.from_utf8("short") }
    for outcome in [
        crypto_pki::mlkem_decapsulate(key, Bytes.from_utf8("short")),
        crypto_pki::mlkem_encapsulation_key(short),
    ] {
        match outcome {
            Ok(_) => println("ok"),
            Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
        }
    }
    match Pki.mlkem_encapsulate(Bytes.from_utf8("short")) {
        Ok(_) => println("ok"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#),
        "true an ML-KEM-1024 ciphertext has 1568 bytes, found 5\n\
         true an ML-KEM decapsulation key is a 64-byte seed, found 5 bytes\n\
         true an ML-KEM encapsulation key has 1184 bytes (ML-KEM-768) or 1568 (ML-KEM-1024), found 5"
    );
}

#[test]
fn a_test_fixes_the_shared_key_by_replacing_mlkem_encapsulate() {
    let source = r#"
use crypto_pki::{Pki, MlKemEncapsulation, Error}

fn session_key(peer: Bytes) -> Result<String, Error> !Pki {
    Ok(Pki.mlkem_encapsulate(peer)?.shared_key.to_hex())
}

test "the session key is the shared key of the encapsulation" {
    let found = mock Pki {
        mlkem_encapsulate(_key) => Ok(MlKemEncapsulation { shared_key: Bytes.from_utf8("k"), ciphertext: Bytes.from_utf8("c") })
    } in {
        session_key(Bytes.from_utf8("peer"))
    }
    assert_eq(found, Ok(Bytes.from_utf8("k").to_hex()))
}
"#;

    assert_eq!(run_test_source(source), Ok(()));
}
