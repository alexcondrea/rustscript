# Cryptography (`std/crypto` and the leaf `crypto_pki`)

What only computes is a **function of the module**: hashes, HMAC, checks of passwords. It takes and gives `Bytes` (`Bytes.from_utf8(text)` turns a text into bytes, `digest.to_hex()` and `digest.to_base64()` write them as text) and needs no `!`. What draws on the system's randomness is a **method of the capability `Crypto`** and requires `!Crypto`, so a test fixes it with `mock Crypto`.

`std/crypto` holds what web apps use every day: SHA-256, SHA-384 and SHA-512, HMAC, HKDF, comparing secrets, Argon2id passwords and random tokens. Everything else, older and newer hashes, checksums, ciphers, keys, signatures, ML-KEM and X.509, is the official leaf `crypto_pki` (see below).

```rust
use std/crypto::{Hash}

pub fn etag(body: String) -> String {
    crypto::hash(Bytes.from_utf8(body)).to_hex()
}

pub fn signature(secret: Bytes, payload: Bytes) -> String {
    crypto::hmac(secret, payload, Hash::Sha512).to_base64_url(false)
}
```

## Hashes

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// SHA-2 (FIPS 180-4); MD5, SHA-1, SHA-224 and SHA-3 are the leaf
// `crypto_pki`.
pub enum Hash {
    Sha256,
    Sha384,
    Sha512,
}

// The digest of `data`: 32 bytes for `Hash::Sha256`.
pub fn hash(data: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// HMAC (RFC 2104) of `message` under `key`, as long as the hash's digest.
pub fn hmac(key: Bytes, message: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
```

## Comparing secrets

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// Whether `a` and `b` are the same bytes, in a time that depends only on
// their lengths: compare a secret (a MAC, a token) this way, never with
// `==`, which stops at the first difference and tells an attacker where.
pub fn constant_time_equal(a: Bytes, b: Bytes) -> Bool
```

A signed webhook is checked by making the tag again and comparing it in constant time:

```rust
use std/crypto

pub fn is_signed(secret: Bytes, body: Bytes, signature: String) -> Bool {
    let expected = crypto::hmac(secret, body).to_hex()
    crypto::constant_time_equal(Bytes.from_utf8(expected), Bytes.from_utf8(signature))
}
```

## Deriving keys

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// `length` bytes of key material derived from `secret` with HKDF (RFC
// 5869); `salt` and `info` may be empty. `Invalid` for more than 255
// digests of the hash.
pub fn hkdf(secret: Bytes, salt: Bytes, info: Bytes, length: Int, algorithm: Hash = Hash::Sha256) -> Result<Bytes, Error>
```

Passwords are stored with `Crypto.hash_password` (Argon2id), below.

## Passwords and tokens

<!-- ignore: part of the contract of std/crypto, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
// Whether `password` is the one an Argon2id `hash` was made from.
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    // An Argon2id hash with a fresh salt, in the PHC text format.
    fn hash_password(password: String) -> Result<String, Error>
    // `bytes` random bytes as hex text; `Bytes.from_hex` reads them back.
    fn random_token(bytes: Int = 32) -> String
}
```

## The leaf `crypto_pki`

The rest of cryptography is the official leaf `crypto_pki` in `leafs/crypto-pki/` of the repository: a package with a native library that `rsc` builds with `cargo` the first time a project uses it, so programs that do not need it do not carry its crates. An app depends on it by path and imports it like any package:

```toml
[dependencies]
crypto_pki = { path = "../rustscript/leafs/crypto-pki" }
```

Its functions are called as `crypto_pki::verify(...)` after `use crypto_pki` (or an import of its types); what draws on randomness is a method of its capability `Pki` (`!Pki`, `mock Pki`). Its `Error` is the standard one; `ErrorKind` comes from `use std/errors::{ErrorKind}`. Its `Hash` has every algorithm of `std/crypto` and more, and its `hash`, `hmac` and `hkdf` take it.

### More hashes and checksums

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
// SHA-2 (FIPS 180-4), SHA-3 (FIPS 202), and SHA-1 and MD5, which are
// broken for signatures and kept for checksums and old protocols.
pub enum Hash {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Sha3_224,
    Sha3_256,
    Sha3_384,
    Sha3_512,
}

pub fn hash(data: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
pub fn hmac(key: Bytes, message: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
pub fn hkdf(secret: Bytes, salt: Bytes, info: Bytes, length: Int, algorithm: Hash = Hash::Sha256) -> Result<Bytes, Error>
// `length` bytes, up to 1 GiB, of SHAKE128 or SHAKE256 (FIPS 202);
// another strength is a compile error where it is a literal.
pub fn shake(data: Bytes, length: Int, strength: Int = 256) -> Bytes
// Checksums for errors in transmission and storage, and hashes for hash
// tables, not for secrets: CRC-32 (IEEE, as in gzip, zip and PNG), CRC-32C
// (Castagnoli, as in iSCSI and ext4), CRC-64 (ISO and ECMA), Adler-32 (as
// in zlib), and FNV-1 and FNV-1a with 32 and 64 bits.
pub enum Checksum {
    Crc32,
    Crc32c,
    Crc64Iso,
    Crc64Ecma,
    Adler32,
    Fnv32,
    Fnv32a,
    Fnv64,
    Fnv64a,
}

// The checksum of `data`; a 32-bit one is its value from 0 up, a 64-bit
// one its 64 bits as an `Int`, negative when the highest bit is set.
pub fn checksum(data: Bytes, algorithm: Checksum = Checksum::Crc32) -> Int
// `length` bytes, up to 1 MiB, of a key derived from a password with
// PBKDF2 (RFC 8018) over HMAC; fewer than one iteration is a compile error
// where it is a literal.
pub fn pbkdf2(password: Bytes, salt: Bytes, iterations: Int, length: Int, algorithm: Hash = Hash::Sha256) -> Bytes
```

PBKDF2 is for formats and protocols that prescribe it; passwords are stored with `Crypto.hash_password` of `std/crypto`.

### Encrypting

`Pki.seal` encrypts and authenticates in one step, with a cipher that tells when the bytes were changed (AEAD): it draws a fresh random nonce for every call and puts it in front of the ciphertext, so there is no nonce to keep or to reuse by mistake. `crypto_pki::open` reads it back. Raw block modes (CBC, CTR) without authentication are not offered: bytes changed on the way would decrypt to garbage instead of an error.

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
// AES in GCM mode (NIST SP 800-38D) with a key of 16, 24 or 32 bytes,
// and ChaCha20-Poly1305 (RFC 8439) with a key of 32 bytes.
pub enum Cipher {
    AesGcm,
    ChaCha20Poly1305,
}

// The plaintext of bytes `Pki.seal` made with the same key, cipher and
// associated data. `Invalid` for a key of the wrong length, and for bytes
// sealed with another key or associated data, or changed since.
pub fn open(key: Bytes, sealed: Bytes, associated: Bytes = Bytes.from_utf8(""), cipher: Cipher = Cipher::AesGcm) -> Result<Bytes, Error>

pub capability Pki {
    // `plaintext` encrypted and authenticated together with `associated`,
    // which is not encrypted but must be the same to open it: a fresh
    // random 12-byte nonce, the ciphertext and a 16-byte tag.
    fn seal(key: Bytes, plaintext: Bytes, associated: Bytes = Bytes.from_utf8(""), cipher: Cipher = Cipher::AesGcm) -> Result<Bytes, Error>
}
```

<!-- ignore: uses the leaf crypto_pki, which a single file cannot depend on; the leaf's tests run the same calls -->
```rust,ignore
use crypto_pki::{Pki, Error}

pub fn store_note(key: Bytes, owner: String, note: String) -> Result<String, Error> !Pki {
    // The owner is bound to the note: opened under another owner, it fails.
    Ok(Pki.seal(key, Bytes.from_utf8(note), Bytes.from_utf8(owner))?.to_base64())
}

pub fn read_note(key: Bytes, owner: String, stored: String) -> Result<String, Error> {
    let sealed = Bytes.from_base64(stored) ?? Bytes.from_utf8("")
    Ok(crypto_pki::open(key, sealed, Bytes.from_utf8(owner))?.to_utf8())
}
```

A key is 32 random bytes: `Random.bytes(32)` (`std/random`), or `crypto::hkdf` of a longer secret.

### Signing and agreeing on secrets

A key is a value: the kind and the DER bytes of the key, PKCS#8 for a private key and SubjectPublicKeyInfo for a public one. It is stored as bytes, and written to and read from PEM with `std/encoding`, so a key from OpenSSL or another language reads as it is. Generating a key and signing are methods of `Pki`; checking a signature and agreeing on a secret only compute.

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
// Ed25519 signs (RFC 8032), X25519 agrees on secrets (RFC 7748), P-256
// and P-384 (FIPS 186-5) do both, signing with ECDSA, and RSA (RFC 8017)
// signs and encrypts.
pub enum KeyKind {
    Ed25519,
    X25519,
    P256,
    P384,
    Rsa,
}

// How RSA pads a signature: PSS, or PKCS #1 v1.5 (JWT's RS256).
pub enum RsaPadding {
    Pss,
    Pkcs1v15,
}

// PKCS#8 DER (RFC 5208), in PEM with the label `PRIVATE KEY`.
pub struct PrivateKey {
    pub kind: KeyKind,
    pub der: Bytes,
}

// SubjectPublicKeyInfo DER (RFC 5280), in PEM with the label `PUBLIC KEY`.
pub struct PublicKey {
    pub kind: KeyKind,
    pub der: Bytes,
}

// PKCS#8 (`PRIVATE KEY`), SEC1 (`EC PRIVATE KEY`) or PKCS#1 (`RSA PRIVATE
// KEY`); `der` is PKCS#8 then.
pub fn parse_private_key(der: Bytes) -> Result<PrivateKey, Error>
// SubjectPublicKeyInfo (`PUBLIC KEY`) or PKCS#1 (`RSA PUBLIC KEY`).
pub fn parse_public_key(der: Bytes) -> Result<PublicKey, Error>
pub fn public_key(key: PrivateKey) -> Result<PublicKey, Error>
// `false` for a wrong signature and for a key that does not sign; `hash`
// and `padding` are those of an RSA signature, whose PSS salt may be as
// long as the hash or as long as the key allows.
pub fn verify(key: PublicKey, message: Bytes, signature: Bytes, hash: Hash = Hash::Sha256, padding: RsaPadding = RsaPadding::Pss) -> Bool
// The plaintext of RSA-OAEP bytes `Pki.encrypt` made with the same hash.
pub fn decrypt(key: PrivateKey, ciphertext: Bytes, hash: Hash = Hash::Sha256) -> Result<Bytes, Error>
// ECDH: 32 bytes on X25519, the x-coordinate on P-256 and P-384; derive
// keys from it with `hkdf`.
pub fn shared_secret(key: PrivateKey, peer: PublicKey) -> Result<Bytes, Error>

pub capability Pki {
    // `bits` is the size of an RSA key, 2048 to 16384.
    fn generate_key(kind: KeyKind, bits: Int = 2048) -> PrivateKey
    // Ed25519; ECDSA with the curve's own hash (SHA-256 on P-256, SHA-384
    // on P-384) as `r` and `s` side by side, 64 or 96 bytes; RSA over
    // `hash` (SHA-1 or SHA-2) with `padding`, PSS with a salt as long as
    // the hash.
    fn sign(key: PrivateKey, message: Bytes, hash: Hash = Hash::Sha256, padding: RsaPadding = RsaPadding::Pss) -> Result<Bytes, Error>
    // RSA-OAEP: at most the key's bytes less twice the hash and 2 (190
    // bytes for 2048 bits and SHA-256).
    fn encrypt(key: PublicKey, message: Bytes, hash: Hash = Hash::Sha256) -> Result<Bytes, Error>
}
```

`hash` and `padding` matter only to RSA: Ed25519 and ECDSA have their own, so there is one `sign` for every kind of key. RSA encrypts only a short message; for more, seal it with a random key and encrypt that key. `sign` gives an ECDSA signature as `r` and `s` side by side, the form JWT (ES256, ES384) and WebCrypto use; `verify` reads that form and the ASN.1 DER one OpenSSL and X.509 use. A key read from a file:

<!-- ignore: uses the leaf crypto_pki, which a single file cannot depend on; the leaf's tests run the same calls -->
```rust,ignore
use crypto_pki::{Pki, PrivateKey, Error}
use std/encoding

pub fn signing_key(pem: String) -> Result<PrivateKey, Error> {
    match encoding::parse_pem(pem)?[0] {
        Some(block) => crypto_pki::parse_private_key(block.data),
        None => Err(Error { message: "no PEM block" }),
    }
}

pub fn signed(pem: String, body: Bytes) -> Result<String, Error> !Pki {
    Ok(Pki.sign(signing_key(pem)?, body)?.to_base64_url(false))
}
```

### Post-quantum key exchange (ML-KEM)

ML-KEM (FIPS 203, Go's `crypto/mlkem`) agrees on a 32-byte key in a way a quantum computer is not known to break. One side keeps a decapsulation key and hands out its encapsulation key; the other side encapsulates: it gets a fresh shared key and a ciphertext, which it sends back; the first side decapsulates the ciphertext into the same key. The keys and the ciphertext are the bytes FIPS 203 gives them, the same as Go's `Bytes()`, so they travel to and from other implementations as they are.

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
// ML-KEM-768, the usual one, and ML-KEM-1024.
pub enum MlKem {
    MlKem768,
    MlKem1024,
}

// The decapsulation key as its 64-byte seed; keep it secret.
pub struct MlKemKey {
    pub params: MlKem,
    pub seed: Bytes,
}

pub struct MlKemEncapsulation {
    pub shared_key: Bytes,
    pub ciphertext: Bytes,
}

// 1184 bytes on ML-KEM-768, 1568 on ML-KEM-1024.
pub fn mlkem_encapsulation_key(key: MlKemKey) -> Result<Bytes, Error>
// A changed ciphertext, or one for another key, gives an unrelated key and
// no error (implicit rejection); a wrong length is `Invalid`.
pub fn mlkem_decapsulate(key: MlKemKey, ciphertext: Bytes) -> Result<Bytes, Error>

pub capability Pki {
    fn mlkem_generate(params: MlKem = MlKem::MlKem768) -> MlKemKey
    // The parameter set follows from the length of the key.
    fn mlkem_encapsulate(encapsulation_key: Bytes) -> Result<MlKemEncapsulation, Error>
}
```

ML-KEM keys are not `PrivateKey` and `PublicKey` values: they do not sign, and encapsulating gives two values where `shared_secret` gives one. Derive keys from the shared key with `hkdf`, or seal with it directly; a wrong ciphertext shows itself when the first sealed message does not open.

<!-- ignore: uses the leaf crypto_pki, which a single file cannot depend on; the leaf's tests run the same calls -->
```rust,ignore
use crypto_pki::{Pki, MlKemKey, Error}

// The server keeps `key` and publishes `crypto_pki::mlkem_encapsulation_key(key)?`.
pub fn client_hello(server_key: Bytes) -> Result<(Bytes, Bytes), Error> !Pki {
    let sent = Pki.mlkem_encapsulate(server_key)?
    Ok((sent.shared_key, sent.ciphertext))
}

pub fn server_accept(key: MlKemKey, ciphertext: Bytes) -> Result<Bytes, Error> {
    crypto_pki::mlkem_decapsulate(key, ciphertext)
}
```

### Certificates

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
// What an X.509 certificate (RFC 5280) says. `subject` and `issuer` are
// distinguished names as text (RFC 4514, `CN=example.com,O=Example`);
// `serial` is the serial number in hex; the names are those of the
// subject alternative name extension; `public_key` is `None` for a key of
// a kind `KeyKind` does not have; `der` is the whole certificate.
pub struct Certificate {
    pub subject: String,
    pub issuer: String,
    pub serial: String,
    pub not_before: DateTime,
    pub not_after: DateTime,
    pub dns_names: List<String>,
    pub email_addresses: List<String>,
    pub ip_addresses: List<String>,
    pub uris: List<String>,
    pub is_ca: Bool,
    pub public_key: PublicKey?,
    pub der: Bytes,
}

// The certificate in DER bytes (a `CERTIFICATE` block of PEM).
pub fn parse_certificate(der: Bytes) -> Result<Certificate, Error>
// Whether `issuer` issued `certificate`: `certificate` names it as its
// issuer, `issuer` is a CA, and its key made the signature (RSA PKCS #1
// v1.5, ECDSA or Ed25519; `false` for RSA-PSS). One link only.
pub fn issued_by(certificate: Certificate, issuer: Certificate) -> Bool
// `Ok` when a chain runs from `leaf` through some of `intermediates` up to
// one of `roots`, each certificate valid at `at`, `leaf` names `host` when
// given, and none of `crls` revokes a certificate of it; `Invalid` with
// what failed.
pub fn verify_chain(leaf: Certificate, intermediates: List<Certificate>, roots: List<Certificate>, at: DateTime, host: String? = None, crls: List<Crl> = []) -> Result<(), Error>
// The root CAs Mozilla trusts for TLS servers, bundled with the leaf.
pub fn system_roots() -> List<Certificate>
```

`verify_chain` checks a whole chain the way a TLS client checks a server: the intermediates may come in any order, every CA must be allowed to issue, `leaf` must be a certificate for a server (not a CA, and with `serverAuth` among its extended key usages when it lists any), and `host` is matched against its DNS and IP subject alternative names, not its common name. The roots are the ones the program passes: its own CA, or `crypto_pki::system_roots()`, the root CAs Mozilla trusts for TLS servers. That set is bundled with the leaf, so it is the same on every system and in every run, and the operating system's store is not read. Revocation is checked only against the CRLs the program passes as `crls` (see below). The time is an argument, so the check is a plain function and a test pins it:

<!-- ignore: uses the leaf crypto_pki, which a single file cannot depend on; the leaf's tests run the same calls -->
```rust,ignore
use crypto_pki::{Certificate, Error}
use std/list

// The server's chain as it sent it, checked against the one root this
// program trusts.
pub fn check_server(chain: List<Certificate>, root: Certificate, now: DateTime, host: String) -> Result<(), Error> {
    match chain[0] {
        Some(leaf) => crypto_pki::verify_chain(leaf, chain.slice(1), [root], now, Some(host)),
        None => Err(Error { message: "the server sent no certificate" }),
    }
}

// The same chain checked against the roots a browser trusts.
pub fn check_public_server(chain: List<Certificate>, now: DateTime, host: String) -> Result<(), Error> {
    match chain[0] {
        Some(leaf) => crypto_pki::verify_chain(leaf, chain.slice(1), crypto_pki::system_roots(), now, Some(host)),
        None => Err(Error { message: "the server sent no certificate" }),
    }
}
```

### Making certificates

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
// What a new certificate holds; `subject` is RFC 4514 text, `serial` a
// positive number of at most 20 bytes in hex.
pub struct CertificateTemplate {
    pub subject: String,
    pub serial: String,
    pub not_before: DateTime,
    pub not_after: DateTime,
    pub dns_names: List<String> = [],
    pub email_addresses: List<String> = [],
    pub ip_addresses: List<String> = [],
    pub uris: List<String> = [],
    pub is_ca: Bool = false,
    pub key_usages: List<KeyUsage> = [],
    pub extended_key_usages: List<ExtendedKeyUsage> = [],
}
// DigitalSignature, ContentCommitment, KeyEncipherment, DataEncipherment,
// KeyAgreement, CertSign, CrlSign
pub enum KeyUsage { ... }
// ServerAuth, ClientAuth, CodeSigning, EmailProtection, TimeStamping,
// OcspSigning
pub enum ExtendedKeyUsage { ... }

// A certificate for `key`, signed by `issuer`'s private key `signer`, or
// self-signed by the private half of `key` without `issuer`.
pub fn create_certificate(template: CertificateTemplate, key: PublicKey, signer: PrivateKey, issuer: Certificate? = None) -> Result<Certificate, Error>

// A certificate signing request (PKCS #10): what it asks for, and `der`.
pub struct CertificateRequest {
    pub subject: String,
    pub dns_names: List<String>,
    pub email_addresses: List<String>,
    pub ip_addresses: List<String>,
    pub uris: List<String>,
    pub public_key: PublicKey?,
    pub der: Bytes,
}
pub fn create_csr(subject: String, key: PrivateKey, dns_names: List<String> = [], ip_addresses: List<String> = [], email_addresses: List<String> = [], uris: List<String> = []) -> Result<CertificateRequest, Error>
// `Invalid` also when the request's signature does not hold for its key.
pub fn parse_csr(der: Bytes) -> Result<CertificateRequest, Error>
```

`create_certificate` gives the same `Certificate` that `parse_certificate` reads from its `der`, so it goes straight into `issued_by` and `verify_chain`, or into PEM with `encoding::build_pem` and the label `CERTIFICATE`. Ed25519 keys sign as Ed25519, P-256 and P-384 keys with ECDSA and the curve's hash, RSA keys with PKCS #1 v1.5 and SHA-256; an X25519 key cannot be the key of a certificate. Every one of these signatures is deterministic, so the same arguments make the same bytes and the functions need no capability; draw the serial from `Crypto.random_token(16)` of `std/crypto` where it must be unpredictable. With `issuer`, `signer` must be the private key of `issuer` and `issuer` a CA; the new certificate names `issuer`'s subject exactly as it stands, so a CA made elsewhere can issue too, as long as each part of its name holds one attribute. `Invalid` says what does not fit: a subject that is no RFC 4514 name, a serial of zero or longer than 20 bytes, `not_after` before `not_before`, a signer that does not match.

A CA, a server certificate it issues, and the request a server would send:

<!-- ignore: uses the leaf crypto_pki, which a single file cannot depend on; the leaf's tests run the same calls -->
```rust,ignore
use crypto_pki::{Certificate, CertificateRequest, CertificateTemplate, ExtendedKeyUsage, KeyUsage, PrivateKey, Error}

pub fn make_ca(key: PrivateKey, from: DateTime, until: DateTime) -> Result<Certificate, Error> {
    let template = CertificateTemplate { subject: "CN=Example Root,O=Example", serial: "01", not_before: from, not_after: until, is_ca: true, key_usages: [KeyUsage::CertSign, KeyUsage::CrlSign] }
    crypto_pki::create_certificate(template, crypto_pki::public_key(key)?, key)
}

// What a server sends to be certified.
pub fn ask(key: PrivateKey, host: String) -> Result<CertificateRequest, Error> {
    crypto_pki::create_csr("CN=${host}", key, [host])
}

// The CA certifies what a request asks for, once its signature holds.
pub fn certify(request: Bytes, serial: String, ca: Certificate, ca_key: PrivateKey, from: DateTime, until: DateTime) -> Result<Certificate, Error> {
    let asked = crypto_pki::parse_csr(request)?
    let Some(key) = asked.public_key else {
        return Err(Error { message: "the request holds a key of a kind this module does not know" })
    }
    let template = CertificateTemplate { subject: asked.subject, serial: serial, not_before: from, not_after: until, dns_names: asked.dns_names, ip_addresses: asked.ip_addresses, extended_key_usages: [ExtendedKeyUsage::ServerAuth] }
    crypto_pki::create_certificate(template, key, ca_key, Some(ca))
}
```

### Revocation lists

<!-- ignore: part of the contract of the leaf crypto_pki -->
```rust,ignore
pub struct Crl {
    pub issuer: String,
    pub number: String?,
    pub this_update: DateTime,
    pub next_update: DateTime?,
    pub revoked: List<RevokedCertificate>,
    pub der: Bytes,
}
pub struct RevokedCertificate {
    pub serial: String,
    pub revoked_at: DateTime,
}

// The CRL in DER bytes (an `X509 CRL` block of PEM).
pub fn parse_crl(der: Bytes) -> Result<Crl, Error>
// Whether `issuer` issued `crl`: its name, a CA allowed to sign CRLs, its
// key's signature (`false` for RSA-PSS).
pub fn crl_issued_by(crl: Crl, issuer: Certificate) -> Bool
// A CRL revoking `revoked`, signed by `signer`, the private key of `issuer`.
pub fn create_crl(revoked: List<RevokedCertificate>, number: String, this_update: DateTime, next_update: DateTime, signer: PrivateKey, issuer: Certificate) -> Result<Crl, Error>
```

A CA publishes a certificate revocation list (CRL) of the serial numbers it has revoked. `verify_chain` takes the lists the program has in `crls`: a certificate of the chain is revoked when a CRL its own issuer signed lists its serial, and the error names it. A CRL whose signature `crl_issued_by` cannot check (RSA-PSS) does not count. A CRL counts whatever its `this_update` and `next_update` say, so fetching a fresh one is the program's job; with no `crls` nothing is checked for revocation. `create_crl` signs as `create_certificate` does, deterministically; `number` should grow with every list the CA issues, and an issuer whose key usages leave out `CrlSign` is `Invalid`.

<!-- ignore: uses the leaf crypto_pki, which a single file cannot depend on; the leaf's tests run the same calls -->
```rust,ignore
use crypto_pki::{Certificate, Crl, PrivateKey, RevokedCertificate, Error}

// A CA's list of what it revoked, due again in a week.
pub fn publish(revoked: List<RevokedCertificate>, number: String, now: DateTime, ca: Certificate, ca_key: PrivateKey) -> Result<Crl, Error> {
    crypto_pki::create_crl(revoked, number, now, now + Duration.hours(7 * 24), ca_key, ca)
}

// A client certificate checked against the CA and its latest list.
pub fn check_client(client: Certificate, ca: Certificate, crl: Crl, now: DateTime) -> Result<(), Error> {
    crypto_pki::verify_chain(client, [], [ca], now, None, [crl])
}
```

