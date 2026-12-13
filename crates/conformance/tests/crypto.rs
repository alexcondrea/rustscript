//! `std/crypto`: SHA-2 hashes, HMAC and HKDF checked against published test
//! vectors, the former spellings `sha256`/`hmac_sha256`, and what moved to
//! the leaf `crypto_pki`.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/crypto::{{Hash, Error, ErrorKind}}\n\nfn main() -> Result<(), Error> {{\n    let abc = Bytes.from_utf8(\"abc\")\n{body}\n    Ok(())\n}}\n"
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
fn sha384_and_sha512_give_their_published_digests_of_abc() {
    assert_eq!(
        (
            hex_of("crypto::hash(abc, Hash::Sha384)"),
            hex_of("crypto::hash(abc, Hash::Sha512)")
        ),
        (
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7".to_string(),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f".to_string()
        )
    );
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
            r#"    match crypto::hkdf(abc, abc, abc, 255 * 32 + 1) {
        Ok(_) => println("derived"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true HKDF makes at most 8160 bytes with this hash, asked for 8161"
    );
}

#[test]
fn hkdf_asked_for_any_length_answers_without_running_out_of_memory() {
    assert_eq!(
        printed(
            r#"    match crypto::hkdf(abc, abc, abc, 9223372036854775807) {
        Ok(_) => println("derived"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#
        ),
        "true HKDF makes at most 8160 bytes with this hash, asked for 9223372036854775807"
    );
}

#[test]
fn a_hash_of_the_leaf_is_no_variant_of_std_crypto() {
    let errors = check_source(
        "use std/crypto::{Hash}\n\npub fn digest() -> Bytes {\n    crypto::hash(Bytes.from_utf8(\"a\"), Hash::Md5)\n}\n",
    );

    assert!(
        errors.iter().any(|error| error.message.contains("Md5")),
        "{errors:?}"
    );
}

#[test]
fn a_function_that_moved_to_the_leaf_names_it() {
    assert_eq!(
        only("use std/crypto\n\npub fn digest() -> Int {\n    crypto::checksum(Bytes.from_utf8(\"a\"))\n}\n"),
        (
            "`crypto::checksum` is in the official leaf `crypto_pki`, not in `std/crypto`".to_string(),
            "add the leaf `crypto_pki` from `leafs/` of the RustScript repository to `[dependencies]` in `rsc.toml`, write `use crypto_pki` and call `crypto_pki::checksum(...)`".to_string()
        )
    );
}
