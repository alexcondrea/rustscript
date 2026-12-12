//! The client side of TLS for `Http.send`, `Net.connect` and `Mail.send`: which servers
//! are trusted and how the client proves itself, read from the `Tls` value
//! of the call; and the configuration a server answers TLS with.

use std::sync::Arc;

use rsc_vm::{StructVal, Value};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};

/// What a `Tls` asks for; every field at its default is the built-in roots
/// and no client certificate.
pub(crate) struct TlsOptions {
    root_certificates: String,
    client_certificate: String,
    client_key: String,
    accept_any_certificate: bool,
    only_tls13: bool,
}

impl TlsOptions {
    pub(crate) fn from_value(value: Option<&Value>) -> TlsOptions {
        let fields = match value {
            Some(Value::Struct(tls)) => Some(tls.as_ref()),
            _ => None,
        };
        let text = |name: &str| match fields.and_then(|tls| field(tls, name)) {
            Some(Value::String(text)) => text.to_string(),
            _ => String::new(),
        };
        TlsOptions {
            root_certificates: text("root_certificates"),
            client_certificate: text("client_certificate"),
            client_key: text("client_key"),
            accept_any_certificate: matches!(
                fields.and_then(|tls| field(tls, "insecure_accept_any_certificate")),
                Some(Value::Bool(true))
            ),
            only_tls13: matches!(
                fields.and_then(|tls| field(tls, "min_version")),
                Some(Value::Enum(version)) if version.variant == "Tls13"
            ),
        }
    }

    /// Whether the defaults are asked for, which the agent has without a
    /// configuration of its own.
    pub(crate) fn is_default(&self) -> bool {
        self.root_certificates.is_empty()
            && self.client_certificate.is_empty()
            && self.client_key.is_empty()
            && !self.accept_any_certificate
            && !self.only_tls13
    }

    /// The TLS versions the client offers.
    fn versions(&self) -> &'static [&'static rustls::SupportedProtocolVersion] {
        static ONLY_TLS13: &[&rustls::SupportedProtocolVersion] = &[&rustls::version::TLS13];
        if self.only_tls13 {
            ONLY_TLS13
        } else {
            rustls::DEFAULT_VERSIONS
        }
    }

    /// The configuration, or what is wrong with the PEM text it was given.
    pub(crate) fn client_config(&self) -> Result<Arc<ClientConfig>, String> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_protocol_versions(self.versions())
            .map_err(|e| format!("TLS cannot be set up: {e}"))?;
        let builder = if self.accept_any_certificate {
            builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(AcceptAny(provider)))
        } else {
            builder.with_root_certificates(self.roots()?)
        };
        let config = match (
            self.client_certificate.is_empty(),
            self.client_key.is_empty(),
        ) {
            (true, true) => builder.with_no_client_auth(),
            (false, false) => {
                let chain = certificates(&self.client_certificate, "client_certificate")?;
                let key =
                    PrivateKeyDer::from_pem_slice(self.client_key.as_bytes()).map_err(|_| {
                        "`client_key` holds no PEM private key (`-----BEGIN PRIVATE KEY-----`)"
                            .to_string()
                    })?;
                builder
                    .with_client_auth_cert(chain, key)
                    .map_err(|e| format!("`client_certificate` and `client_key` do not fit: {e}"))?
            }
            _ => {
                return Err(
                    "`client_certificate` and `client_key` are given together or not at all"
                        .to_string(),
                );
            }
        };
        Ok(Arc::new(config))
    }

    /// The TLS settings of an SMTP connection to `host`, or what is wrong
    /// with the PEM text it was given, in the words of [`Self::client_config`].
    pub(crate) fn smtp_parameters(
        &self,
        host: &str,
    ) -> Result<lettre::transport::smtp::client::TlsParameters, String> {
        use lettre::transport::smtp::client::{
            Certificate, CertificateStore, Identity, TlsParameters, TlsVersion,
        };
        self.client_config()?;
        let mut builder = TlsParameters::builder(host.to_string())
            .set_min_tls_version(if self.only_tls13 {
                TlsVersion::Tlsv13
            } else {
                TlsVersion::Tlsv12
            })
            .dangerous_accept_invalid_certs(self.accept_any_certificate);
        if !self.root_certificates.is_empty() {
            builder = builder.certificate_store(CertificateStore::None);
            for root in certificates(&self.root_certificates, "root_certificates")? {
                let root = Certificate::from_der(root.to_vec()).map_err(|e| {
                    format!("a certificate of `root_certificates` cannot be trusted: {e}")
                })?;
                builder = builder.add_root_certificate(root);
            }
        }
        if !self.client_certificate.is_empty() {
            let identity = Identity::from_pem(
                self.client_certificate.as_bytes(),
                self.client_key.as_bytes(),
            )
            .map_err(|e| format!("`client_certificate` and `client_key` do not fit: {e}"))?;
            builder = builder.identify_with(identity);
        }
        builder
            .build_rustls()
            .map_err(|e| format!("TLS cannot be set up: {e}"))
    }

    fn roots(&self) -> Result<RootCertStore, String> {
        let mut roots = RootCertStore::empty();
        if self.root_certificates.is_empty() {
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            return Ok(roots);
        }
        for certificate in certificates(&self.root_certificates, "root_certificates")? {
            roots.add(certificate).map_err(|e| {
                format!("a certificate of `root_certificates` cannot be trusted: {e}")
            })?;
        }
        Ok(roots)
    }
}

/// The configuration of a server that answers HTTPS with the certificate
/// chain and private key in the PEM files `certificate` and `key`.
pub(crate) fn server_config(
    certificate: &std::path::Path,
    key: &std::path::Path,
) -> Result<Arc<rustls::ServerConfig>, String> {
    let read = |path: &std::path::Path| {
        std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read the TLS file `{}`: {e}", path.display()))
    };
    let mut config = server_config_of_pem(
        &read(certificate)?,
        &certificate.display().to_string(),
        &read(key)?,
        &key.display().to_string(),
    )?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// The configuration of a server that answers TLS with the certificate
/// chain `certificate` and the private key `key`, PEM text each, which
/// messages call `certificate_name` and `key_name`.
pub(crate) fn server_config_of_pem(
    certificate: &str,
    certificate_name: &str,
    key: &str,
    key_name: &str,
) -> Result<rustls::ServerConfig, String> {
    let chain = certificates(certificate, certificate_name)?;
    let key = PrivateKeyDer::from_pem_slice(key.as_bytes()).map_err(|_| {
        format!("`{key_name}` holds no PEM private key (`-----BEGIN PRIVATE KEY-----`)")
    })?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS cannot be set up: {e}"))?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| format!("the TLS certificate and key do not fit: {e}"))
}

fn certificates(pem: &str, name: &str) -> Result<Vec<CertificateDer<'static>>, String> {
    let found: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(pem.as_bytes())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("`{name}` is not PEM text"))?;
    if found.is_empty() {
        return Err(format!(
            "`{name}` holds no PEM certificate (`-----BEGIN CERTIFICATE-----`)"
        ));
    }
    Ok(found)
}

fn field<'a>(s: &'a StructVal, name: &str) -> Option<&'a Value> {
    s.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

/// Takes any certificate: `insecure_accept_any_certificate`. The signatures
/// of the handshake are still checked, so the server holds the key of the
/// certificate it sent.
#[derive(Debug)]
struct AcceptAny(Arc<CryptoProvider>);

impl ServerCertVerifier for AcceptAny {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
