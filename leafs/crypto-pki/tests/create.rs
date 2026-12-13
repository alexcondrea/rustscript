//! Making certificates, certificate signing requests and revocation lists
//! with the leaf, checked with `issued_by`, `verify_chain` and OpenSSL.

mod support;

use support::{check_source, run_source};

const ED25519_KEY: &str = "MC4CAQAwBQYDK2VwBCIEIHgYOblzTt/bhn98zXwTdEtXei7+CN9RdVgnOBnP4SwU";
const P256_KEY: &str = "MHcCAQEEIAWHj81X5Q+9KBdp4/eLQsbfhGsDv/GL/MvTJ59pQlv0oAoGCCqGSM49AwEHoUQDQgAEDzkmMVNjt0S1JS6ExauCPTQctZ1hhsBGAEMa1JliJx3dw/bxYntUjhWhx0W8vK/1F+e8YcAtjBBWYtf4ijbjvw==";
const P384_KEY: &str = "MIGkAgEBBDCyUK4mikeeYfQVEEgSKSsIrtHn1Lmx0vO+JnS3cSQtxCFDDSDXcFk58sTvJ+zPCK2gBwYFK4EEACKhZANiAAQKdiCczwCutqfkx3O5cnnZvsU5MBW2LQYtiAakbpV1XUD2OH6Q3ChTls+KBNYS/fsOyJhBeKhu3fOhYmyy6VzKl7pegR0vIreD6LK5H28GyEK8Cxtw1oYQkWDB4/u8RrM=";
const RSA_KEY: &str = "MIIEogIBAAKCAQEAzTCu7GZnHQrgzrmLrQqBkkS1SCTb6LrIqnhP91AtPAJTsQgvqa72OizCKh+ZDcWbaf8zMeCGSQ/N0y5d0SBo2zYMX447IQWxU8Ry/zWdKvmz41qf0MnAa8aHoDfGhFthBxyoxNq8Bxx5JpqTyQ9UGMrAtjIsY6Xtjpzyr/uL008d5eCMPaGmBWRg3hjUtQLWIbw0RPLrx0r6MIsO0yQk4RQh3V5JYCKIvkC7m5ju9KP+EM4Xo8CJ1IX5OyCfn/m6UBOfBTMIHf7swDAWfs5DoWVKjSt91eK4iTCKyvvLjxdMa1d4hUz58LlCDlDuEegtMRnNiMa4bE8I1R7TonaT+wIDAQABAoIBAA29kYPZz6ni4pm1VHnVVvFD50faKrJztPWwHNrDjw6SW/xiP0mDopApaHndp9LY8BwHBOygIR30uvnGBG5OrKGRWv7DIt6GkmYOT7fGEAJNZRMigcqU2BffhubfFUzOZGRPh6sMYsRZzxsbWtjUop25EMf3+tT+yuEJTY8kryu1OoEKUxq8IC/7rXeJny5qNk2qAvoIBYrxUb60zA3WsjjBe6Xw9MtWTiHC01uZoZhpLuy3IKK6smF/Ksy2UjZOPZfdTFfPJbeMt8aUEMRonxyNDFSRrTjDc0p4hkjJkpZHJ2KBJ0YsOEsSW9z8QZSsleDfTGOcyUgXO4AjUwcQROECgYEA9eUVqV8dD4qX9j4zapTWBCCU9WYeAzp9IYHdIqFHMB8BpTTsiY9asHgd3T27hMRdB6yaqvoqBc7ZDmg6ICSGopGhb8ABupu9e9ZJEvn2naOZkp9GcHucatVYhYbm6rnVzF6oTXEVdCG45ZDX27pQYwxAIt8nm3iFN0kvnokJ8nMCgYEA1Z9eV1rZWU1sjPg5pJx1MB7sVOreHF7Tt6BCWlPYrMT3l3xFabNHO/CupQ9K0J4DQhzCr96Ns35BOBABgph4+IK9YcyNfr1DJxFEMFREmg/ohaFmy31P+8Ue8nv41mt05BbrV0uLkktJ2BNhH1qxvA8o7LgY27mK/9I8GU+FDlkCgYAYBijGon9RXGYabdtSJ3Z9cr16+F4oTJebJXf4gS9WWUEs5e3SRspCgYnRas2eXB0GuetmlwhyBtKYIMDFESyCR54xL947YCn0Jmx/SSK6JhjEBYG5TaprmaqLaTG4by2fSQRChLDm5sCM1Ujxs9NUygaeIZVaED1buG/JmnP5VwKBgBPkpm1uGWV2j1BFYWDR7RvRFWMHCC4OKpskAmnU+w2DvibOPMyOFGkhjbHzTZ1FybnjYcHs8LcxX7Nv0iQuPL2vtyEfYmHWECXYNshlYIoURywCjscOYV9pyOr93nthQF5pP/s+Hr494p+LlnTMBlcj9kStFCuKCMav9kbJH/PpAoGAN1PB823VNemmM7I6kdj8jWXLo6pocF/fyNjN9Kn+lourhpTIysEWqspYyZB2vXV/O5V+2g30l6JNCcXOkz2jPj/TTtTOIeTYIrF3sXVFQ9s4Gj5VTTEN2Vf1+CKkekg0lFRf3U76Z6JK28X4+denA94HJhJUT/hSKqjOINj2am8=";
const X25519_KEY: &str = "MC4CAQAwBQYDK2VuBCIEIJjl4vvytmqHfvkOX7W9fKMwJYFWvwOs19SEiiPeQrpi";
/// OpenSSL made a P-256 CA whose name holds a `PrintableString`, `UTF8String`s
/// and an `IA5String`, and its key.
const OPENSSL_CA_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIICHDCCAcGgAwIBAgIUMHqrT4zPaBBfKSyx3MGnBEJg7JgwCgYIKoZIzj0EAwIw\nWjELMAkGA1UEBhMCREUxFTATBgNVBAoMDEV4YW1wbGUgR21iSDEVMBMGA1UEAwwM\nRXhhbXBsZSBSb290MR0wGwYJKoZIhvcNAQkBFg5jYUBleGFtcGxlLmNvbTAgFw0y\nNjEyMTIxMzEzNDRaGA8yMTI2MTExODEzMTM0NFowWjELMAkGA1UEBhMCREUxFTAT\nBgNVBAoMDEV4YW1wbGUgR21iSDEVMBMGA1UEAwwMRXhhbXBsZSBSb290MR0wGwYJ\nKoZIhvcNAQkBFg5jYUBleGFtcGxlLmNvbTBZMBMGByqGSM49AgEGCCqGSM49AwEH\nA0IABHY7WElEL8YzcZ84LTOKgRFK5KFdthYImolcJzFrE+XDfT6M8k/bP7p5PlcG\nODwFkjiYpD/02+hG8rtcS9JXboyjYzBhMB0GA1UdDgQWBBSYsVBw8C43AW2Ibw5R\nzj6LHdnUuTAfBgNVHSMEGDAWgBSYsVBw8C43AW2Ibw5Rzj6LHdnUuTAPBgNVHRMB\nAf8EBTADAQH/MA4GA1UdDwEB/wQEAwIBBjAKBggqhkjOPQQDAgNJADBGAiEA0IL0\nufx/bY92Ny4p3GSSJZsMICKmfkYWXCgjBJpKZ5sCIQC5F7dbSrvRWB9F4EZjbchr\nkgSlfKlICDpQLZ2ho1XQSQ==\n-----END CERTIFICATE-----";
/// OpenSSL made an RSA CA with `RSA_KEY`, and a leaf for `pss.example`
/// with serial `2a` that it signed with RSA-PSS.
const PSS_CA_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIDCTCCAfGgAwIBAgIUVGXJDuh1nNoMAIc7AWvIUUD+wNMwDQYJKoZIhvcNAQEL\nBQAwEzERMA8GA1UEAwwIUFNTIFJvb3QwIBcNMjYxMjEyMTMyNDUwWhgPMjEyNjEx\nMTgxMzI0NTBaMBMxETAPBgNVBAMMCFBTUyBSb290MIIBIjANBgkqhkiG9w0BAQEF\nAAOCAQ8AMIIBCgKCAQEAzTCu7GZnHQrgzrmLrQqBkkS1SCTb6LrIqnhP91AtPAJT\nsQgvqa72OizCKh+ZDcWbaf8zMeCGSQ/N0y5d0SBo2zYMX447IQWxU8Ry/zWdKvmz\n41qf0MnAa8aHoDfGhFthBxyoxNq8Bxx5JpqTyQ9UGMrAtjIsY6Xtjpzyr/uL008d\n5eCMPaGmBWRg3hjUtQLWIbw0RPLrx0r6MIsO0yQk4RQh3V5JYCKIvkC7m5ju9KP+\nEM4Xo8CJ1IX5OyCfn/m6UBOfBTMIHf7swDAWfs5DoWVKjSt91eK4iTCKyvvLjxdM\na1d4hUz58LlCDlDuEegtMRnNiMa4bE8I1R7TonaT+wIDAQABo1MwUTAdBgNVHQ4E\nFgQUK/Zs2szn2a+P2OnvqB3jW93PFjgwHwYDVR0jBBgwFoAUK/Zs2szn2a+P2Onv\nqB3jW93PFjgwDwYDVR0TAQH/BAUwAwEB/zANBgkqhkiG9w0BAQsFAAOCAQEAMkIR\n4ood4JPcQZwvN9Mau9xW5FCw6lc+eldOu7rIPdREfhypvY3YhebWTIqgpYrWKAgA\n0e4sD+O3uvOHo1n0mCWcLRon3FLNtVa+h3DXUqj+4b2sMljZ8Nm8COAtUMGoJnKE\nzeWIhavtjcd2CiS0MiTc5AdT9+IfbFtgUhjLTh3YeU8HAWDZJpzx6CwLF26J1r7V\nGs8e4AewHR6MzBE7u0aaF9+UHhiaQf6ojdcLNuXAsCebb99hUSttWlh1UopnFSlz\nbtT+dxjhygQPKMSY7lSi7r0I2Qwhi9nd0uRmkcrUO1hxcQUp12ridxJgV/RM3zP8\nOyJPoSGyTh3U0bghrw==\n-----END CERTIFICATE-----";
const PSS_LEAF_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIICqDCCAVygAwIBAgIBKjBBBgkqhkiG9w0BAQowNKAPMA0GCWCGSAFlAwQCAQUA\noRwwGgYJKoZIhvcNAQEIMA0GCWCGSAFlAwQCAQUAogMCASAwEzERMA8GA1UEAwwI\nUFNTIFJvb3QwIBcNMjYxMjEyMTMyNDUwWhgPMjEyNjExMTgxMzI0NTBaMBYxFDAS\nBgNVBAMMC3Bzcy5leGFtcGxlMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEOKpE\nhWoh8vfV/8pIj/GfhyU5Q+oWMjqxB7qMqyks9p/rE8DMgSMDOXjpGXOUIO7jVZop\necWLf/Ch6dHuWuIu1aNlMGMwFgYDVR0RBA8wDYILcHNzLmV4YW1wbGUwCQYDVR0T\nBAIwADAdBgNVHQ4EFgQUQ3yzbrmgKPZPSl2r+uxs6nxZ0t8wHwYDVR0jBBgwFoAU\nK/Zs2szn2a+P2OnvqB3jW93PFjgwQQYJKoZIhvcNAQEKMDSgDzANBglghkgBZQME\nAgEFAKEcMBoGCSqGSIb3DQEBCDANBglghkgBZQMEAgEFAKIDAgEgA4IBAQCIbPLM\nCCAKAdoHFugcjtXpRcl5mFSDDx/rX5DOmOR76UfDl6Zzg5M2rWpsCkIv1S4tvguX\nbpvNKT0+mql/vNSZAPfNFiutXE2pUUtk32EsQ1tyOz2m/Cgh5bfmRqzgs3U2pkP5\n5Af/BhDqP8LmIrChbg5AK1jy7avOBzHh5vI8j+Y3yN3s5cW5jIADrTEG5+VHA4uF\nDyngnoIR5FFWng4fnw/UbHnXKj+bM6kc9A06tNWU4nEqelT+6Uz5Upg1OHamSerz\nw/ymDybJk/Buczhto6v4VF/G7+TBqTouO/a7gzu2bukiEg1/XYf92Z8079wxza7q\nU+2zp7CLpKBWR6d9\n-----END CERTIFICATE-----";
const OPENSSL_CA_KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgNaPnd6+EPuF2saZ1zm/RByDo/Vfne/gN+vxyUHiPJIShRANCAAR2O1hJRC/GM3GfOC0zioERSuShXbYWCJqJXCcxaxPlw30+jPJP2z+6eT5XBjg8BZI4mKQ/9NvoRvK7XEvSV26M";

/// Runs `body` in a `main` with the keys `ed25519`, `p256`, `p384`, `rsa`
/// and `x25519`, the dates `start`, `end` and `at` between them, and a
/// self-signed P-256 CA `ca`.
fn created(body: &str) -> String {
    let source = format!(
        "use crypto_pki::{{Certificate, CertificateTemplate, Crl, RevokedCertificate, KeyUsage, ExtendedKeyUsage, PrivateKey, PublicKey, Error}}\nuse std/errors::{{ErrorKind}}\nuse std/encoding::{{PemBlock}}\nuse std/text\n\nfn key(base64: String) -> Result<PrivateKey, Error> {{\n    crypto_pki::parse_private_key(Bytes.from_base64(base64) ?? Bytes.from_utf8(\"\"))\n}}\n\nfn day(text: String) -> DateTime {{\n    DateTime.parse(text) ?? DateTime.from_unix(0)\n}}\n\nfn main() -> Result<(), Error> {{\n    let ed25519 = key(\"{ED25519_KEY}\")?\n    let p256 = key(\"{P256_KEY}\")?\n    let p384 = key(\"{P384_KEY}\")?\n    let rsa = key(\"{RSA_KEY}\")?\n    let x25519 = key(\"{X25519_KEY}\")?\n    let start = day(\"2026-01-01T00:00:00Z\")\n    let end = day(\"2036-01-01T00:00:00Z\")\n    let at = day(\"2030-01-01T00:00:00Z\")\n    let ca = crypto_pki::create_certificate(CertificateTemplate {{ subject: \"CN=Test Root,O=Test,C=DE\", serial: \"ff\", not_before: start, not_after: end, is_ca: true, key_usages: [KeyUsage::CertSign, KeyUsage::CrlSign] }}, crypto_pki::public_key(p256)?, p256)?\n{body}\n    Ok(())\n}}\n"
    );
    run_source(&source).unwrap_or_else(|error| error)
}

/// The message of the `Invalid` error `call` gives, or what went wrong.
fn invalid(call: &str) -> String {
    created(&format!(
        "    match {call} {{\n        Ok(_) => println(\"made\"),\n        Err(e) => println(\"${{e.kind == ErrorKind::Invalid}} ${{e.message}}\"),\n    }}"
    ))
}

const LEAF: &str = r#"    let leaf = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=api.example.com", serial: "1001", not_before: start, not_after: end, dns_names: ["api.example.com"], ip_addresses: ["192.0.2.7"], extended_key_usages: [ExtendedKeyUsage::ServerAuth] }, crypto_pki::public_key(ed25519)?, p256, Some(ca))?
"#;

#[test]
fn a_self_signed_ca_reads_back_as_written() {
    assert_eq!(
        created(
            r#"    println("${ca.subject} | ${ca.issuer} | ${ca.serial} ${ca.is_ca} ${ca.not_before == start} ${ca.not_after == end}")"#
        ),
        "CN=Test Root,O=Test,C=DE | CN=Test Root,O=Test,C=DE | ff true true true"
    );
}

#[test]
fn a_leaf_the_ca_issued_holds_for_its_host() {
    assert_eq!(
        created(&format!(
            "{LEAF}    println(\"${{crypto_pki::issued_by(leaf, ca)}} ${{leaf.dns_names}} ${{leaf.ip_addresses}} ${{leaf.is_ca}}\")\n    println(\"${{crypto_pki::verify_chain(leaf, [], [ca], at, Some(\"api.example.com\"))}}\")"
        )),
        "true [\"api.example.com\"] [\"192.0.2.7\"] false\nOk(())"
    );
}

#[test]
fn a_leaf_the_ca_issued_is_not_valid_for_another_host() {
    assert_eq!(
        created(&format!(
            "{LEAF}    match crypto_pki::verify_chain(leaf, [], [ca], at, Some(\"www.example.com\")) {{\n        Ok(_) => println(\"ok\"),\n        Err(e) => println(e.message),\n    }}"
        )),
        "the certificate is not valid for `www.example.com`"
    );
}

#[test]
fn a_leaf_past_its_not_after_has_expired() {
    assert_eq!(
        created(
            r#"    let old = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=old.example", serial: "02", not_before: day("2020-01-01T00:00:00Z"), not_after: day("2021-01-01T00:00:00Z"), dns_names: ["old.example"] }, crypto_pki::public_key(p384)?, p256, Some(ca))?
    match crypto_pki::verify_chain(old, [], [ca], at, Some("old.example")) {
        Ok(_) => println("ok"),
        Err(e) => println(e.message),
    }"#
        ),
        "a certificate of the chain has expired at `at`"
    );
}

#[test]
fn every_kind_of_signing_key_issues_and_signs_itself() {
    assert_eq!(
        created(
            r#"    for signer in [ed25519, p256, p384, rsa] {
        let root = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=Root", serial: "01", not_before: start, not_after: end, is_ca: true }, crypto_pki::public_key(signer)?, signer)?
        let leaf = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=leaf", serial: "02", not_before: start, not_after: end, dns_names: ["leaf.example"] }, crypto_pki::public_key(rsa)?, signer, Some(root))?
        let chain = crypto_pki::verify_chain(leaf, [], [root], at, Some("leaf.example"))
        println("${signer.kind} ${crypto_pki::issued_by(root, root)} ${crypto_pki::issued_by(leaf, root)} ${chain}")
    }"#
        ),
        "KeyKind::Ed25519 true true Ok(())\nKeyKind::P256 true true Ok(())\nKeyKind::P384 true true Ok(())\nKeyKind::Rsa true true Ok(())"
    );
}

#[test]
fn the_same_arguments_make_the_same_certificate() {
    assert_eq!(
        created(&format!(
            "{}    let again = crypto_pki::create_certificate(CertificateTemplate {{ subject: \"CN=api.example.com\", serial: \"1001\", not_before: start, not_after: end, dns_names: [\"api.example.com\"], ip_addresses: [\"192.0.2.7\"], extended_key_usages: [ExtendedKeyUsage::ServerAuth] }}, crypto_pki::public_key(ed25519)?, p256, Some(ca))?\n    println(\"${{again.der == leaf.der}}\")",
            LEAF
        )),
        "true"
    );
}

#[test]
fn a_ca_openssl_made_issues_with_its_name_as_it_stands() {
    let pem = OPENSSL_CA_PEM.replace('\n', "\\n");
    assert_eq!(
        created(&format!(
            "    let openssl_ca = crypto_pki::parse_certificate((encoding::parse_pem(\"{pem}\")?[0]?.data) ?? Bytes.from_utf8(\"\"))?\n    let leaf = crypto_pki::create_certificate(CertificateTemplate {{ subject: \"CN=svc.example\", serial: \"0a\", not_before: start, not_after: end, dns_names: [\"svc.example\"] }}, crypto_pki::public_key(p384)?, key(\"{OPENSSL_CA_KEY}\")?, Some(openssl_ca))?\n    println(\"${{leaf.issuer == openssl_ca.subject}} ${{crypto_pki::issued_by(leaf, openssl_ca)}} ${{crypto_pki::verify_chain(leaf, [], [openssl_ca], at, Some(\"svc.example\"))}}\")"
        )),
        "true true Ok(())"
    );
}

#[test]
fn a_serial_of_zero_is_invalid() {
    assert_eq!(
        invalid(
            r#"crypto_pki::create_certificate(CertificateTemplate { subject: "CN=x", serial: "00", not_before: start, not_after: end }, crypto_pki::public_key(p256)?, p256)"#
        ),
        "true `serial` is a positive number; found `00`"
    );
}

#[test]
fn a_self_signed_certificate_signed_by_another_key_is_invalid() {
    assert_eq!(
        invalid(
            r#"crypto_pki::create_certificate(CertificateTemplate { subject: "CN=x", serial: "01", not_before: start, not_after: end }, crypto_pki::public_key(p384)?, p256)"#
        ),
        "true `signer` is not the private half of `key`; a certificate without `issuer` signs itself"
    );
}

#[test]
fn a_signer_that_is_not_the_issuers_key_is_invalid() {
    assert_eq!(
        invalid(
            r#"crypto_pki::create_certificate(CertificateTemplate { subject: "CN=x", serial: "01", not_before: start, not_after: end }, crypto_pki::public_key(p384)?, p384, Some(ca))"#
        ),
        "true `signer` is not the private key of `issuer`"
    );
}

#[test]
fn a_certificate_that_is_no_ca_cannot_issue() {
    assert_eq!(
        invalid(&format!(
            "{{\n{LEAF}    crypto_pki::create_certificate(CertificateTemplate {{ subject: \"CN=x\", serial: \"01\", not_before: start, not_after: end }}, crypto_pki::public_key(p384)?, ed25519, Some(leaf))\n    }}"
        )),
        "true `issuer` is no CA and cannot issue certificates"
    );
}

#[test]
fn an_x25519_key_cannot_be_the_key_of_a_certificate() {
    assert_eq!(
        invalid(
            r#"crypto_pki::create_certificate(CertificateTemplate { subject: "CN=x", serial: "01", not_before: start, not_after: end }, crypto_pki::public_key(x25519)?, p256, Some(ca))"#
        ),
        "true an X25519 key cannot sign, so it cannot be the key of a certificate or a request; use Ed25519, P256, P384 or Rsa"
    );
}

#[test]
fn not_after_before_not_before_is_invalid() {
    assert_eq!(
        invalid(
            r#"crypto_pki::create_certificate(CertificateTemplate { subject: "CN=x", serial: "01", not_before: end, not_after: start }, crypto_pki::public_key(p256)?, p256)"#
        ),
        "true `not_after` lies before `not_before`"
    );
}

#[test]
fn a_subject_that_is_no_distinguished_name_is_invalid() {
    assert_eq!(
        invalid(
            r#"crypto_pki::create_certificate(CertificateTemplate { subject: "example.com", serial: "01", not_before: start, not_after: end }, crypto_pki::public_key(p256)?, p256)"#
        ),
        "true `example.com` is no distinguished name; write it as `CN=example.com,O=Example`"
    );
}

#[test]
fn a_request_reads_back_with_its_names_and_key() {
    assert_eq!(
        created(
            r#"    let request = crypto_pki::create_csr("CN=svc.example,O=Test", p384, ["svc.example"], ["192.0.2.9"], ["ops@example.com"], ["spiffe://example/svc"])?
    let read = crypto_pki::parse_csr(request.der)?
    println("${read.subject} ${read.dns_names} ${read.ip_addresses} ${read.email_addresses} ${read.uris} ${read.public_key == Some(crypto_pki::public_key(p384)?)}")"#
        ),
        "CN=svc.example,O=Test [\"svc.example\"] [\"192.0.2.9\"] [\"ops@example.com\"] [\"spiffe://example/svc\"] true"
    );
}

#[test]
fn a_ca_issues_what_a_request_asks_for() {
    assert_eq!(
        created(
            r#"    let request = crypto_pki::parse_csr(crypto_pki::create_csr("CN=svc.example", ed25519, ["svc.example"])?.der)?
    let Some(key) = request.public_key else { return Err(Error { message: "no key" }) }
    let leaf = crypto_pki::create_certificate(CertificateTemplate { subject: request.subject, serial: "05", not_before: start, not_after: end, dns_names: request.dns_names }, key, p256, Some(ca))?
    println("${crypto_pki::verify_chain(leaf, [], [ca], at, Some("svc.example"))}")"#
        ),
        "Ok(())"
    );
}

#[test]
fn bytes_that_hold_no_request_are_invalid() {
    assert!(
        invalid(r#"crypto_pki::parse_csr(Bytes.from_utf8("no request"))"#)
            .starts_with("true the bytes are no certificate signing request in DER")
    );
}

#[test]
fn a_changed_request_does_not_hold() {
    assert_eq!(
        invalid(
            r#"{
        let der = crypto_pki::create_csr("CN=svc.example", p256)?.der
        crypto_pki::parse_csr(Bytes.from_hex(der.to_hex().replace("737663", "737664")) ?? der)
    }"#
        ),
        "true the request's signature does not hold for its own key (or the key is of a kind this module does not know)"
    );
}

#[test]
fn a_request_without_a_key_is_a_compile_error() {
    let diagnostics = check_source(
        "use crypto_pki::{CertificateRequest, Error}\n\npub fn ask() -> Result<CertificateRequest, Error> {\n    crypto_pki::create_csr(\"CN=x\")\n}\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
}

/// `LEAF` and a CRL of `ca` that revokes the serial `revoked`.
fn revoking(revoked: &str) -> String {
    format!(
        "{LEAF}    let crl = crypto_pki::create_crl([RevokedCertificate {{ serial: \"{revoked}\", revoked_at: start }}], \"01\", start, end, p256, ca)?\n"
    )
}

#[test]
fn a_crl_reads_back_as_written() {
    assert_eq!(
        created(&format!(
            "{}    let read = crypto_pki::parse_crl(crl.der)?\n    println(\"${{read.issuer}} | ${{read.number}} ${{read.this_update == start}} ${{read.next_update == Some(end)}} ${{read.revoked[0]?.serial}} ${{read.revoked[0]?.revoked_at == Some(start)}} ${{read.der == crl.der}}\")",
            revoking("1001")
        )),
        "CN=Test Root,O=Test,C=DE | Some(\"01\") true true Some(\"1001\") true true"
    );
}

#[test]
fn a_crl_is_issued_by_its_ca_only() {
    assert_eq!(
        created(&format!(
            "{}    let other = crypto_pki::create_certificate(CertificateTemplate {{ subject: \"CN=Other Root\", serial: \"07\", not_before: start, not_after: end, is_ca: true }}, crypto_pki::public_key(p384)?, p384)?\n    println(\"${{crypto_pki::crl_issued_by(crl, ca)}} ${{crypto_pki::crl_issued_by(crl, other)}}\")",
            revoking("1001")
        )),
        "true false"
    );
}

#[test]
fn a_chain_whose_leaf_a_crl_revokes_does_not_hold() {
    assert_eq!(
        created(&format!(
            "{}    match crypto_pki::verify_chain(leaf, [], [ca], at, Some(\"api.example.com\"), [crl]) {{\n        Ok(_) => println(\"ok\"),\n        Err(e) => println(\"${{e.kind == ErrorKind::Invalid}} ${{e.message}}\"),\n    }}",
            revoking("1001")
        )),
        "true the certificate `CN=api.example.com` with serial `1001` is revoked by a CRL of `CN=Test Root,O=Test,C=DE`"
    );
}

#[test]
fn a_crl_revoking_another_serial_leaves_the_chain_holding() {
    assert_eq!(
        created(&format!(
            "{}    println(\"${{crypto_pki::verify_chain(leaf, [], [ca], at, Some(\"api.example.com\"), [crl])}}\")",
            revoking("1002")
        )),
        "Ok(())"
    );
}

#[test]
fn a_crl_of_another_ca_revokes_nothing_in_the_chain() {
    assert_eq!(
        created(&format!(
            "{LEAF}    let other = crypto_pki::create_certificate(CertificateTemplate {{ subject: \"CN=Other Root\", serial: \"07\", not_before: start, not_after: end, is_ca: true }}, crypto_pki::public_key(p384)?, p384)?\n    let crl = crypto_pki::create_crl([RevokedCertificate {{ serial: \"1001\", revoked_at: start }}], \"01\", start, end, p384, other)?\n    println(\"${{crypto_pki::verify_chain(leaf, [], [ca], at, None, [crl])}}\")"
        )),
        "Ok(())"
    );
}

#[test]
fn a_revoked_intermediate_breaks_the_chain_below_it() {
    assert_eq!(
        created(
            r#"    let intermediate = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=Intermediate", serial: "0b", not_before: start, not_after: end, is_ca: true }, crypto_pki::public_key(p384)?, p256, Some(ca))?
    let leaf = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=deep.example", serial: "0c", not_before: start, not_after: end, dns_names: ["deep.example"] }, crypto_pki::public_key(ed25519)?, p384, Some(intermediate))?
    let crl = crypto_pki::create_crl([RevokedCertificate { serial: "0b", revoked_at: start }], "02", start, end, p256, ca)?
    println("${crypto_pki::verify_chain(leaf, [intermediate], [ca], at, Some("deep.example"))}")
    match crypto_pki::verify_chain(leaf, [intermediate], [ca], at, Some("deep.example"), [crl]) {
        Ok(_) => println("ok"),
        Err(e) => println(e.message),
    }"#
        ),
        "Ok(())\nthe certificate `CN=Intermediate` with serial `0b` is revoked by a CRL of `CN=Test Root,O=Test,C=DE`"
    );
}

#[test]
fn a_crl_revokes_a_leaf_its_ca_signed_with_rsa_pss() {
    let read = |pem: &str| {
        format!(
            "crypto_pki::parse_certificate((encoding::parse_pem(\"{}\")?[0]?.data) ?? Bytes.from_utf8(\"\"))?",
            pem.replace('\n', "\\n")
        )
    };
    assert_eq!(
        created(&format!(
            "    let pss_ca = {}\n    let pss_leaf = {}\n    let crl = crypto_pki::create_crl([RevokedCertificate {{ serial: \"2a\", revoked_at: start }}], \"01\", start, end, rsa, pss_ca)?\n    println(\"${{crypto_pki::issued_by(pss_leaf, pss_ca)}} ${{crypto_pki::verify_chain(pss_leaf, [], [pss_ca], at)}}\")\n    match crypto_pki::verify_chain(pss_leaf, [], [pss_ca], at, None, [crl]) {{\n        Ok(_) => println(\"ok\"),\n        Err(e) => println(e.message),\n    }}",
            read(PSS_CA_PEM),
            read(PSS_LEAF_PEM)
        )),
        "false Ok(())\nthe certificate `CN=pss.example` with serial `2a` is revoked by a CRL of `CN=PSS Root`"
    );
}

#[test]
fn a_ca_without_crl_sign_among_its_key_usages_cannot_issue_a_crl() {
    assert_eq!(
        invalid(
            r#"{
        let issuing = crypto_pki::create_certificate(CertificateTemplate { subject: "CN=Issuing", serial: "08", not_before: start, not_after: end, is_ca: true, key_usages: [KeyUsage::CertSign] }, crypto_pki::public_key(p384)?, p384)?
        crypto_pki::create_crl([], "01", start, end, p384, issuing)
    }"#
        ),
        "true `issuer` lists key usages without `CrlSign`, so it cannot issue a CRL"
    );
}

#[test]
fn a_crl_due_before_it_is_issued_is_invalid() {
    assert_eq!(
        invalid(r#"crypto_pki::create_crl([], "01", end, start, p256, ca)"#),
        "true `next_update` lies before or at `this_update`"
    );
}

#[test]
fn bytes_that_hold_no_crl_are_invalid() {
    assert!(
        invalid(r#"crypto_pki::parse_crl(Bytes.from_utf8("no list"))"#)
            .starts_with("true the bytes are no certificate revocation list in DER")
    );
}

#[cfg(unix)]
#[test]
fn openssl_verifies_a_request_a_certificate_and_a_crl() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    let Ok(version) = Command::new("openssl").arg("version").output() else {
        eprintln!("openssl is not on PATH; skipped");
        return;
    };
    if !version.status.success() {
        return;
    }
    let pems = created(&format!(
        "{}    let request = crypto_pki::create_csr(\"CN=svc.example\", p256, [\"svc.example\"])?\n    println(encoding::build_pem([PemBlock {{ label: \"CERTIFICATE REQUEST\", data: request.der }}, PemBlock {{ label: \"CERTIFICATE\", data: ca.der }}, PemBlock {{ label: \"CERTIFICATE\", data: leaf.der }}, PemBlock {{ label: \"X509 CRL\", data: crl.der }}]))",
        revoking("1001")
    ));
    let block = |label: &str, nth: usize| {
        let begin = format!("-----BEGIN {label}-----");
        let end = format!("-----END {label}-----");
        let start = pems
            .match_indices(&begin)
            .nth(nth)
            .map(|(at, _)| at)
            .unwrap_or_default();
        let stop = pems[start..]
            .find(&end)
            .map(|at| start + at + end.len())
            .unwrap_or(pems.len());
        format!("{}\n", &pems[start..stop])
    };
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new("openssl")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("openssl runs");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input.as_bytes())
            .expect("written");
        let output = child.wait_with_output().expect("openssl ends");
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    };
    let request = run(
        &["req", "-noout", "-verify", "-subject"],
        &block("CERTIFICATE REQUEST", 0),
    );
    let dir = std::env::temp_dir().join(format!("rsc-x509-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let ca = dir.join("ca.pem");
    std::fs::write(&ca, block("CERTIFICATE", 0)).expect("ca written");
    let chain = run(
        &[
            "verify",
            "-CAfile",
            ca.to_str().expect("utf-8 path"),
            "-attime",
            "1893456000",
        ],
        &block("CERTIFICATE", 1),
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        (
            request.contains("verify OK"),
            request.contains("CN=svc.example"),
            chain.trim_end()
        ),
        (true, true, "stdin: OK"),
        "{request}{chain}"
    );
}
