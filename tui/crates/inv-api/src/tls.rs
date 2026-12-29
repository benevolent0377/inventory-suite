//! Certificate pinning for the backend's self-signed TLS certificate.
//!
//! The backend prints `SHA-256 fingerprint: …` on first start. Pinning that
//! exact certificate is safer than disabling verification and needs no CA.
use std::fmt;
use std::sync::Arc;

use rustls::DigitallySignedStruct;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::{Digest, Sha256};

/// A SHA-256 certificate fingerprint.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint([u8; 32]);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FingerprintError {
    #[error("fingerprint must be 64 hex digits (32 bytes), got {0}")]
    WrongLength(usize),
    #[error("fingerprint contains non-hex character '{0}'")]
    NotHex(char),
}

impl Fingerprint {
    /// Accepts `AB:CD:…`, `abcd…`, or the full openssl line
    /// `sha256 Fingerprint=AB:CD:…`.
    pub fn parse(raw: &str) -> Result<Self, FingerprintError> {
        let value = raw.rsplit('=').next().unwrap_or(raw);
        let hex: Vec<char> = value
            .chars()
            .filter(|c| !c.is_whitespace() && *c != ':')
            .collect();
        if let Some(bad) = hex.iter().find(|c| !c.is_ascii_hexdigit()) {
            return Err(FingerprintError::NotHex(*bad));
        }
        if hex.len() != 64 {
            return Err(FingerprintError::WrongLength(hex.len()));
        }
        let mut bytes = [0_u8; 32];
        for (slot, pair) in bytes.iter_mut().zip(hex.chunks(2)) {
            let text: String = pair.iter().collect();
            *slot = u8::from_str_radix(&text, 16).map_err(|_| FingerprintError::NotHex('?'))?;
        }
        Ok(Self(bytes))
    }

    pub fn of(der: &[u8]) -> Self {
        Self(Sha256::digest(der).into())
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self.0.iter().map(|b| format!("{b:02X}")).collect();
        f.write_str(&parts.join(":"))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({self})")
    }
}

#[derive(Debug)]
struct PinnedVerifier {
    expected: Fingerprint,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        // The pin identifies the exact certificate, so hostname and chain
        // checks add nothing; the handshake signature checks below still prove
        // the server holds the matching private key.
        let actual = Fingerprint::of(end_entity.as_ref());
        if actual == self.expected {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(format!(
                "certificate fingerprint mismatch (server presented {actual})"
            )))
        }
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
            &self.provider.signature_verification_algorithms,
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
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// A rustls client config that trusts exactly one certificate.
pub(crate) fn pinned_config(expected: Fingerprint) -> Result<rustls::ClientConfig, rustls::Error> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = Arc::new(PinnedVerifier {
        expected,
        provider: Arc::clone(&provider),
    });
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX: &str = "3C:B0:EC:80:0F:C5:91:C9:1B:D8:1E:4F:3A:64:58:0A:6C:57:4A:8E:2E:87:1F:DD:9D:18:23:7B:EC:EB:46:15";

    #[test]
    fn parses_openssl_output_forms() {
        let a = Fingerprint::parse(HEX).unwrap();
        let b = Fingerprint::parse(&format!("sha256 Fingerprint={HEX}")).unwrap();
        let c = Fingerprint::parse(&HEX.replace(':', "").to_lowercase()).unwrap();
        assert_eq!(a, b);
        assert_eq!(a, c);
        assert_eq!(a.to_string(), HEX);
    }

    #[test]
    fn rejects_bad_fingerprints() {
        assert_eq!(
            Fingerprint::parse("AB:CD"),
            Err(FingerprintError::WrongLength(4))
        );
        assert_eq!(
            Fingerprint::parse(&"G".repeat(64)),
            Err(FingerprintError::NotHex('G'))
        );
    }

    #[test]
    fn digest_of_bytes() {
        // sha256("") is a well-known constant.
        assert_eq!(
            Fingerprint::of(b"")
                .to_string()
                .replace(':', "")
                .to_lowercase(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
