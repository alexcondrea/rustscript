pub struct Error {
    pub message: String,
}

// The hash functions `hash`, `hmac`, `hkdf`, `pbkdf2` and the RSA
// operations use: SHA-2 (FIPS 180-4), SHA-3 (FIPS 202), and SHA-1 and MD5,
// which are broken for signatures and kept for checksums and old protocols.
// `std/crypto` has SHA-256, SHA-384 and SHA-512 without this leaf.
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

// The digest of `data`: 32 bytes for `Hash::Sha256`.
pub fn hash(data: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// HMAC (RFC 2104) of `message` under `key`, as long as the hash's digest.
pub fn hmac(key: Bytes, message: Bytes, algorithm: Hash = Hash::Sha256) -> Bytes
// `length` bytes of SHAKE128 or SHAKE256 (FIPS 202) of `data`.
pub fn shake(data: Bytes, length: Int, strength: Int = 256) -> Bytes
    requires length >= 0 && length <= 1073741824 else "`length` is the number of bytes to make, from 0 up to 1073741824 (1 GiB)"
    requires strength == 128 || strength == 256 else "the strength is 128 (SHAKE128) or 256 (SHAKE256)"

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

// `length` bytes of key material derived from `secret` with HKDF (RFC
// 5869); `salt` and `info` may be empty. `Invalid` for more than 255
// digests of the hash.
pub fn hkdf(secret: Bytes, salt: Bytes, info: Bytes, length: Int, algorithm: Hash = Hash::Sha256) -> Result<Bytes, Error>
    requires length >= 0 else "`length` is the number of bytes to derive, 0 or more"
// `length` bytes of a key derived from a password with PBKDF2 (RFC 8018)
// over HMAC. For storing passwords `Crypto.hash_password` of `std/crypto` is the one to
// use; PBKDF2 is for formats and protocols that prescribe it.
pub fn pbkdf2(password: Bytes, salt: Bytes, iterations: Int, length: Int, algorithm: Hash = Hash::Sha256) -> Bytes
    requires iterations >= 1 else "PBKDF2 runs at least one iteration; formats ask for 600000 with SHA-256"
    requires length >= 0 && length <= 1048576 else "`length` is the number of bytes to derive, from 0 up to 1048576 (1 MiB)"
// The authenticated ciphers `Pki.seal` and `crypto_pki::open` use: AES in
// GCM mode (NIST SP 800-38D) with a key of 16, 24 or 32 bytes, and
// ChaCha20-Poly1305 (RFC 8439) with a key of 32 bytes.
pub enum Cipher {
    AesGcm,
    ChaCha20Poly1305,
}

// The plaintext of bytes `Pki.seal` made with the same key, cipher and
// associated data. `Invalid` for a key of the wrong length, and for bytes
// sealed with another key or associated data, or changed since.
pub fn open(key: Bytes, sealed: Bytes, associated: Bytes = Bytes.from_utf8(""), cipher: Cipher = Cipher::AesGcm) -> Result<Bytes, Error>
// The kinds of public-key pairs: Ed25519 signs (RFC 8032), X25519 agrees
// on secrets (RFC 7748), P-256 and P-384 (FIPS 186-5) do both, signing
// with ECDSA, and RSA (RFC 8017) signs and encrypts.
pub enum KeyKind {
    Ed25519,
    X25519,
    P256,
    P384,
    Rsa,
}

// How RSA pads a signature: PSS, or PKCS #1 v1.5, which older protocols
// and JWT's RS256 use.
pub enum RsaPadding {
    Pss,
    Pkcs1v15,
}

// A private key as its PKCS#8 DER bytes (RFC 5208): kept as a value,
// stored as bytes, written to PEM with `encoding::build_pem` and the label
// `PRIVATE KEY`.
pub struct PrivateKey {
    pub kind: KeyKind,
    pub der: Bytes,
}

// A public key as its SubjectPublicKeyInfo DER bytes (RFC 5280), in PEM
// with the label `PUBLIC KEY`.
pub struct PublicKey {
    pub kind: KeyKind,
    pub der: Bytes,
}

// The private key in DER bytes: PKCS#8 (`PRIVATE KEY`), SEC1 (`EC PRIVATE
// KEY`) or PKCS#1 (`RSA PRIVATE KEY`), whose `der` is then PKCS#8. `Invalid` for anything else,
// and for an algorithm or curve other than those of `KeyKind`.
pub fn parse_private_key(der: Bytes) -> Result<PrivateKey, Error>
// The public key in SubjectPublicKeyInfo (`PUBLIC KEY`) or PKCS#1 (`RSA
// PUBLIC KEY`) DER bytes.
pub fn parse_public_key(der: Bytes) -> Result<PublicKey, Error>
// The public half of a private key. `Invalid` when `der` does not hold a
// key of its `kind`.
pub fn public_key(key: PrivateKey) -> Result<PublicKey, Error>
// Whether `signature` is one `Pki.sign` made of `message` with the
// private half of `key`; `false` for a key that does not sign. An ECDSA
// signature may also be in ASN.1 DER, as OpenSSL makes it. `hash` and
// `padding` are those of an RSA signature; a PSS one may have a salt as
// long as the hash or as long as the key allows.
pub fn verify(key: PublicKey, message: Bytes, signature: Bytes, hash: Hash = Hash::Sha256, padding: RsaPadding = RsaPadding::Pss) -> Bool
// The plaintext of RSA-OAEP `ciphertext` that `Pki.encrypt` made for
// the public half of `key` with the same hash. `Invalid` for another key,
// hash or changed bytes, and for a key other than RSA.
pub fn decrypt(key: PrivateKey, ciphertext: Bytes, hash: Hash = Hash::Sha256) -> Result<Bytes, Error>
// The secret `key` and the peer's public key agree on (ECDH): 32 bytes on
// X25519, the x-coordinate on P-256 and P-384. Hash it, or derive keys
// from it with `hkdf`, before using it as a key. `Invalid` for keys of two
// kinds, an Ed25519 key, and a peer key of small order.
pub fn shared_secret(key: PrivateKey, peer: PublicKey) -> Result<Bytes, Error>
// The parameter sets of ML-KEM (FIPS 203), the post-quantum key
// encapsulation: ML-KEM-768, the usual one, and ML-KEM-1024.
pub enum MlKem {
    MlKem768,
    MlKem1024,
}

// An ML-KEM decapsulation key as its 64-byte seed, the form FIPS 203 and
// Go's `DecapsulationKey.Bytes` use. Keep it secret; anyone with the seed
// opens every ciphertext made for it.
pub struct MlKemKey {
    pub params: MlKem,
    pub seed: Bytes,
}

// What `Pki.mlkem_encapsulate` gives: the 32-byte key both sides now
// share, and the ciphertext to send to the holder of the decapsulation key.
pub struct MlKemEncapsulation {
    pub shared_key: Bytes,
    pub ciphertext: Bytes,
}

// The encapsulation key to hand out for `key`: 1184 bytes on ML-KEM-768,
// 1568 on ML-KEM-1024. `Invalid` for a seed that is not 64 bytes long.
pub fn mlkem_encapsulation_key(key: MlKemKey) -> Result<Bytes, Error>
// The shared key in `ciphertext`, 32 bytes. A ciphertext of the right
// length that was not made for `key` or was changed on the way gives a key
// unrelated to the sender's and no error (implicit rejection), so the
// first message sealed with it fails to open. `Invalid` for a seed that is
// not 64 bytes long and a ciphertext of another length than the parameter
// set's (1088 bytes on ML-KEM-768, 1568 on ML-KEM-1024).
pub fn mlkem_decapsulate(key: MlKemKey, ciphertext: Bytes) -> Result<Bytes, Error>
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

// The certificate in DER bytes (a `CERTIFICATE` block of PEM). `Invalid`
// for bytes that hold no certificate.
pub fn parse_certificate(der: Bytes) -> Result<Certificate, Error>
// Whether `issuer` issued `certificate`: `certificate` names it as its
// issuer, `issuer` is a CA, and its key made the signature (RSA PKCS #1
// v1.5, ECDSA or Ed25519; `false` for RSA-PSS). One link only, with no
// dates or host names: `verify_chain` checks a whole chain.
pub fn issued_by(certificate: Certificate, issuer: Certificate) -> Bool
// The root CAs Mozilla trusts for TLS servers, bundled with the leaf (the
// same set every run and every system; the operating system's store is
// not read). Each one is a `Certificate` as `parse_certificate` gives it,
// to pass as `roots` to `verify_chain`.
pub fn system_roots() -> List<Certificate>
// `Ok` when a chain runs from `leaf` through some of `intermediates` (in
// any order) up to one of `roots`, every certificate in it valid at `at`,
// the CAs allowed to issue and `leaf` meant for a server, and `leaf` names
// `host` in its subject alternative names when `host` is given. `Invalid`
// with what failed: no chain to a root, a date, a signature, the host, or
// a revoked certificate: one of `crls` that the issuer of a certificate in
// the chain signed (`crl_issued_by`) lists its serial. A CRL counts
// whatever its dates; without `crls` there is no revocation check.
pub fn verify_chain(leaf: Certificate, intermediates: List<Certificate>, roots: List<Certificate>, at: DateTime, host: String? = None, crls: List<Crl> = []) -> Result<(), Error>
// What `create_certificate` writes into a new certificate. `subject` is a
// distinguished name as text (RFC 4514, `CN=example.com,O=Example`), with
// each attribute once; `serial` is a positive number of at most 20 bytes
// in hex, which should be random and unique for the issuer (as
// `Crypto.random_token(16)` of `std/crypto` makes it). The names go into the subject
// alternative name extension; `is_ca` marks a CA, which may issue
// certificates. Without key usages the certificate has no such extension.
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

// What a certificate's key may do (the key usage extension, RFC 5280).
pub enum KeyUsage {
    DigitalSignature,
    ContentCommitment,
    KeyEncipherment,
    DataEncipherment,
    KeyAgreement,
    CertSign,
    CrlSign,
}

// What a certificate is for (the extended key usage extension).
pub enum ExtendedKeyUsage {
    ServerAuth,
    ClientAuth,
    CodeSigning,
    EmailProtection,
    TimeStamping,
    OcspSigning,
}

// A new certificate for `key` as `template` describes it, signed by
// `signer`: with `issuer` as its issuer, `signer` then `issuer`'s private
// key and `issuer` a CA; without one it is self-signed, `signer` then the
// private half of `key`. Ed25519 signs as Ed25519, P-256 and P-384 with
// ECDSA and the curve's hash, RSA with PKCS #1 v1.5 and SHA-256; the
// signature is deterministic, so the same arguments give the same bytes.
// The answer is the `Certificate` `parse_certificate` gives for them.
// `Invalid` for an X25519 key, a name, date or serial a certificate
// cannot hold, `not_after` before `not_before`, and a signer that does not
// match.
pub fn create_certificate(template: CertificateTemplate, key: PublicKey, signer: PrivateKey, issuer: Certificate? = None) -> Result<Certificate, Error>
// What a certificate signing request (PKCS #10, RFC 2986) asks for: the
// subject as text, the alternative names, the key; `der` is the whole
// request, a `CERTIFICATE REQUEST` block of PEM.
pub struct CertificateRequest {
    pub subject: String,
    pub dns_names: List<String>,
    pub email_addresses: List<String>,
    pub ip_addresses: List<String>,
    pub uris: List<String>,
    pub public_key: PublicKey?,
    pub der: Bytes,
}

// A certificate signing request for `subject` (RFC 4514 text, as in
// `CertificateTemplate`) and the alternative names, signed by `key`, as
// `parse_csr` gives it. `Invalid` for an X25519 key and a name a request
// cannot hold.
pub fn create_csr(subject: String, key: PrivateKey, dns_names: List<String> = [], ip_addresses: List<String> = [], email_addresses: List<String> = [], uris: List<String> = []) -> Result<CertificateRequest, Error>
// The certificate signing request in DER bytes. `Invalid` for bytes that
// hold none and for a request whose signature does not hold for its key.
pub fn parse_csr(der: Bytes) -> Result<CertificateRequest, Error>
// A certificate revocation list (RFC 5280, section 5): the CA that
// issued it as text (as `Certificate.issuer`), its number in hex (`None`
// without one), when it was issued and when the next one is due, the
// certificates it revokes, and `der`, the whole list (an `X509 CRL` block
// of PEM).
pub struct Crl {
    pub issuer: String,
    pub number: String?,
    pub this_update: DateTime,
    pub next_update: DateTime?,
    pub revoked: List<RevokedCertificate>,
    pub der: Bytes,
}

// A revoked certificate's serial number in hex (as `Certificate.serial`)
// and when it was revoked.
pub struct RevokedCertificate {
    pub serial: String,
    pub revoked_at: DateTime,
}

// The CRL in DER bytes. `Invalid` for bytes that hold none.
pub fn parse_crl(der: Bytes) -> Result<Crl, Error>
// Whether `issuer` issued `crl`: `crl` names it as its issuer, `issuer` is
// a CA whose key usages, if it lists any, include `CrlSign`, and its key
// made the signature (RSA PKCS #1 v1.5, ECDSA or Ed25519; `false` for
// RSA-PSS, so `verify_chain` passes over a CRL signed that way).
pub fn crl_issued_by(crl: Crl, issuer: Certificate) -> Bool
// A CRL revoking `revoked`, numbered `number` (a positive number in hex,
// one higher with every list), signed by `signer`, the private key of the
// CA `issuer`, deterministically like `create_certificate`. `Invalid` for
// an issuer that is no CA or whose key usages lack `CrlSign`, a signer
// that does not match, `next_update` not after `this_update`, and a
// serial or date a CRL cannot hold.
pub fn create_crl(revoked: List<RevokedCertificate>, number: String, this_update: DateTime, next_update: DateTime, signer: PrivateKey, issuer: Certificate) -> Result<Crl, Error>
pub capability Pki {
    // A new key pair of `kind`; `bits` is the size of an RSA key.
    fn generate_key(kind: KeyKind, bits: Int = 2048) -> PrivateKey
        requires bits >= 2048 && bits <= 16384 else "an RSA key has 2048 to 16384 bits; 2048 and 3072 are usual"
    // The signature of `message`: Ed25519, or ECDSA with the curve's own
    // hash (SHA-256 on P-256, SHA-384 on P-384) as `r` and `s` side by
    // side, 64 or 96 bytes, the form JWT (ES256, ES384) and WebCrypto use.
    // RSA signs the `hash` of the message with `padding`, PSS with a salt
    // as long as the hash. `Invalid` for an X25519 key, and for RSA with a
    // hash other than SHA-1 and SHA-2.
    fn sign(key: PrivateKey, message: Bytes, hash: Hash = Hash::Sha256, padding: RsaPadding = RsaPadding::Pss) -> Result<Bytes, Error>
    // `message` encrypted for the RSA `key` with OAEP and `hash`, at most
    // the key's bytes less twice the hash and 2 long (190 bytes for 2048
    // bits and SHA-256); for more, seal it with a random key and encrypt
    // the key. `Invalid` for a longer message and a key other than RSA.
    fn encrypt(key: PublicKey, message: Bytes, hash: Hash = Hash::Sha256) -> Result<Bytes, Error>
    // `plaintext` encrypted and authenticated together with `associated`,
    // which is not encrypted but must be the same to open it: a fresh
    // random 12-byte nonce, the ciphertext and a 16-byte tag. `Invalid`
    // for a key of the wrong length.
    fn seal(key: Bytes, plaintext: Bytes, associated: Bytes = Bytes.from_utf8(""), cipher: Cipher = Cipher::AesGcm) -> Result<Bytes, Error>
    // A new ML-KEM decapsulation key: a fresh random seed.
    fn mlkem_generate(params: MlKem = MlKem::MlKem768) -> MlKemKey
    // A fresh shared key and the ciphertext that carries it to the holder of
    // the decapsulation key behind `encapsulation_key`; its length says
    // the parameter set. `Invalid` for a key of another length or one whose
    // bytes FIPS 203 does not accept.
    fn mlkem_encapsulate(encapsulation_key: Bytes) -> Result<MlKemEncapsulation, Error>
}
