# The leaf `crypto_pki`

MD5, SHA-1, SHA-224 and SHA-3 hashes, SHAKE, checksums, PBKDF2, AES-GCM and
ChaCha20-Poly1305, Ed25519, ECDSA and RSA keys and signatures, X25519 and
ECDH, RSA-OAEP, ML-KEM, and X.509 certificates, requests and revocation
lists, for RustScript apps. SHA-256/384/512, HMAC, HKDF, Argon2 passwords and random
tokens stay in `std/crypto`. Its contract is `contract.rsx`; the documentation
is the section "The leaf `crypto_pki`" of `docs/src/standard-leafs/crypto.md`.

```toml
[dependencies]
crypto_pki = { path = "../rustscript/leafs/crypto-pki" }
```

`rsc` builds the native library with `cargo build --release` the first time a
project uses the leaf. `cargo test` here runs the unit tests and, through the
`rsc` in `RSC` or in the repository's `target/`, programs that use the leaf in
a temporary app.
