//! `std/encoding`: ASN.1 values read from DER bytes and written back.

use rsc_conformance::run_source;

/// OpenSSL made an RSA leaf a P-256 CA issued, with names in its
/// subjectAltName extension.
const LEAF_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIICqzCCAlGgAwIBAgIDChssMAoGCCqGSM49BAMCMCwxGDAWBgNVBAMMD0V4YW1w\nbGUgUm9vdCBDQTEQMA4GA1UECgwHRXhhbXBsZTAgFw0yNjEyMTAxNjQ5MTlaGA8y\nMTI2MTExNjE2NDkxOVowGjEYMBYGA1UEAwwPd3d3LmV4YW1wbGUuY29tMIIBIjAN\nBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEApT1lMNcYj7i1/qbddNi7WICtdPY/\nJTgsiwtHV0OFO/EK7sPk1kLDioEnKBnOohHIIdm8m7CQqXXFKr2LSBXr9UDWykvy\nr8neNIOOc/hkGG6y3/MKE/K9F7Q0czkH/rBpVK1/WOjEzLpgcETXO3cWeaTp2Bvt\nkwSyZa620KhBXQkXe7kAYitZN7UKAoI2WcRKWGTFl0cFxemV6mG9HGdXhow78YpF\n41SFj8S8nWykZnHdDwzA64sgsYddjeIhzJMNF1fl42gNnyIlLg9MyIaeiDUmk3Zv\nc7Z4K6Bkqu8mhWejSxH7B+XlmcXWF2OYqXje9B0SnDzWD5l0r9aMmQf9HQIDAQAB\no4GmMIGjMFYGA1UdEQRPME2CD3d3dy5leGFtcGxlLmNvbYILZXhhbXBsZS5jb22H\nBMAAAgeBEWFkbWluQGV4YW1wbGUuY29thhRodHRwczovL2V4YW1wbGUuY29tLzAJ\nBgNVHRMEAjAAMB0GA1UdDgQWBBSlRtcMkm0lSR8YdGY9DZa66IwiqjAfBgNVHSME\nGDAWgBT3CxALe7JxocaOzFwAyNInbLfl9TAKBggqhkjOPQQDAgNIADBFAiEA7kjf\n/HEWxDdYiJIyidynJsBVjzgrmn30wHQKbQwplWECIEwvv82znqePx+CmHp4ibaba\ndWFUgmwQxX4AoiYQpMci\n-----END CERTIFICATE-----";

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/encoding::{{DerValue, Error}}\nuse std/crypto\n\nfn hex(text: String) -> Bytes {{\n    Bytes.from_hex(text) ?? Bytes.from_utf8(\"\")\n}}\n\nfn certificate() -> Result<Bytes, Error> {{\n    match encoding::parse_pem(\"{}\")?[0] {{\n        Some(block) => Ok(block.data),\n        None => Err(Error {{ message: \"no PEM block\" }}),\n    }}\n}}\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n",
        LEAF_PEM.replace('\n', "\\n")
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn certificate_is_written_back_to_the_same_bytes() {
    let output = printed(
        r#"    let der = certificate()?
    let again = encoding::build_der(encoding::parse_der(der)?)?
    println("${again == der} ${again.len()}")"#,
    );

    assert_eq!(output, "true 687");
}

#[test]
fn validity_of_a_certificate_reads_as_utc_and_generalized_time() {
    let output = printed(
        r#"    let der = certificate()?
    match encoding::parse_der(der)? {
        DerValue::Sequence(parts) => {
            match parts[0] {
                Some(DerValue::Sequence(fields)) => println("${fields[4]} ${crypto::parse_certificate(der)?.not_after}"),
                _ => (),
            }
        }
        _ => (),
    }"#,
    );

    assert_eq!(
        output,
        "Some(DerValue::Sequence([DerValue::UtcTime(2026-12-10T16:49:19Z), DerValue::GeneralizedTime(2126-11-16T16:49:19Z)])) 2126-11-16T16:49:19Z"
    );
}

#[test]
fn octet_string_of_an_extension_is_read_again() {
    let output = printed(
        r#"    let names = encoding::parse_der(hex("3011820f7777772e6578616d706c652e636f6d"))?
    match names {
        DerValue::Sequence(items) => {
            for item in items {
                match item {
                    DerValue::TaggedBytes { number, data } => println("${number} ${data.to_utf8()}"),
                    _ => (),
                }
            }
        }
        _ => (),
    }"#,
    );

    assert_eq!(output, "2 www.example.com");
}

#[test]
fn value_is_written_as_der() {
    let output = printed(
        r#"    let value = DerValue::Sequence([
        DerValue::Integer(-129),
        DerValue::BigInteger(hex("00ff00000000000000000001")),
        DerValue::BitString { data: hex("a0"), length: 3 },
        DerValue::Boolean(true),
        DerValue::ObjectIdentifier("2.5.29.15"),
        DerValue::PrintableString("Example"),
        DerValue::Tagged { number: 0, children: [DerValue::Null] },
        DerValue::TaggedBytes { number: 2, data: Bytes.from_utf8("a") },
        DerValue::GeneralizedTime(DateTime.from_unix(0)),
    ])
    let der = encoding::build_der(value)?
    println("${der.to_hex()} ${encoding::parse_der(der)? == value}")"#,
    );

    assert_eq!(
        output,
        "303f0202ff7f020c00ff00000000000000000001030205a00101ff0603551d0f13074578616d706c65a0020500820161180f31393730303130313030303030305a true"
    );
}

#[test]
fn cut_off_data_is_invalid() {
    let output = printed(
        r#"    let _ = encoding::parse_der(hex("304d820f7777772e6578616d706c652e636f6d"))?"#,
    );

    assert_eq!(
        output,
        "error: at byte 0: the data ends inside a value ErrorKind::Invalid"
    );
}

#[test]
fn bytes_after_the_value_are_invalid() {
    let output = printed(r#"    let _ = encoding::parse_der(hex("050000"))?"#);

    assert_eq!(
        output,
        "error: 1 bytes follow the value that ends at byte 2; DER holds one value ErrorKind::Invalid"
    );
}

#[test]
fn values_nested_too_deep_are_invalid() {
    let output = printed(
        r#"    var der = hex("0500")
    for _ in 0..70 {
        let length = Bytes.from_int(der.len(), 1).to_hex()
        der = if der.len() < 128 { hex("30${length}${der.to_hex()}") } else { hex("3081${length}${der.to_hex()}") }
    }
    let _ = encoding::parse_der(der)?"#,
    );

    assert!(
        output.contains("nest more than 64 deep ErrorKind::Invalid"),
        "{output}"
    );
}

#[test]
fn big_integer_that_fits_an_int_is_invalid() {
    let output = printed(r#"    let _ = encoding::build_der(DerValue::BigInteger(hex("05")))?"#);

    assert_eq!(
        output,
        "error: the number of this `BigInteger` fits an `Int`; write it as `DerValue::Integer(n)` ErrorKind::Invalid"
    );
}

#[test]
fn object_identifier_that_is_not_dotted_numbers_is_invalid() {
    let output = printed(r#"    let _ = encoding::build_der(DerValue::ObjectIdentifier("rsa"))?"#);

    assert_eq!(
        output,
        "error: `rsa` is no object identifier; one is written like `1.2.840.113549` ErrorKind::Invalid"
    );
}

#[test]
fn utc_time_after_2049_is_invalid() {
    let output = printed(
        r#"    let _ = encoding::build_der(DerValue::UtcTime(DateTime.from_unix(4102444800)))?"#,
    );

    assert_eq!(
        output,
        "error: a `UtcTime` is in the years 1950 to 2049, not 2100; use `DerValue::GeneralizedTime` ErrorKind::Invalid"
    );
}

#[test]
fn big_integer_with_a_needless_leading_byte_is_invalid() {
    let output = printed(
        r#"    let _ = encoding::build_der(DerValue::BigInteger(hex("00000102030405060708090a")))?"#,
    );

    assert_eq!(
        output,
        "error: a `BigInteger` has no needless leading `00` or `ff` byte; a `00` comes first only when the next byte is 80 or more ErrorKind::Invalid"
    );
}
