//! `std/crypto`: hashes, HMAC and SHAKE checked against published test
//! vectors, and the former spellings `sha256`/`hmac_sha256`.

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
