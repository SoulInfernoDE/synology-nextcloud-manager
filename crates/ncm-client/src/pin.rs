//! Certificate checks: a certificate the system trusts passes; otherwise it
//! must be exactly the pinned one (SHA-256 of the DER certificate, hex).
//! Nothing turns verification off.

use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    Trusted,
    Unknown { fingerprint: String },
    Changed { fingerprint: String },
}

pub(crate) type VerdictSlot = Arc<Mutex<Option<Verdict>>>;

/// SHA-256 of a DER certificate, lower-case hex (as the pairing code carries it).
pub fn fingerprint(certificate: &[u8]) -> String {
    hex::encode(Sha256::digest(certificate))
}

#[derive(Debug)]
struct PinningVerifier {
    system: Arc<dyn ServerCertVerifier>,
    provider: Arc<CryptoProvider>,
    pinned: Vec<String>,
    verdict: VerdictSlot,
}

impl PinningVerifier {
    fn record(&self, v: Verdict) {
        if let Ok(mut slot) = self.verdict.lock() {
            *slot = Some(v);
        }
    }
}

impl ServerCertVerifier for PinningVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let presented = fingerprint(end_entity);
        if self.pinned.iter().any(|p| p.eq_ignore_ascii_case(&presented)) {
            self.record(Verdict::Trusted);
            return Ok(ServerCertVerified::assertion());
        }
        match self.system.verify_server_cert(end_entity, intermediates, server_name, ocsp, now) {
            Ok(ok) => {
                self.record(Verdict::Trusted);
                Ok(ok)
            }
            Err(e) => {
                self.record(if !self.pinned.is_empty() {
                    Verdict::Changed { fingerprint: presented }
                } else {
                    Verdict::Unknown { fingerprint: presented }
                });
                Err(e)
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// HTTP clients with the pinning verifier: one that waits for a slow
/// connection, and one that soon tries the next address instead.
pub(crate) fn http_clients(pinned: Vec<String>) -> Result<(reqwest::Client, reqwest::Client, VerdictSlot), Box<dyn std::error::Error>> {
    // aws-lc-rs: rustls' own default, with post-quantum key exchange
    // (X25519MLKEM768) preferred; DSM falls back to X25519.
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let system = Arc::new(rustls_platform_verifier::Verifier::new(provider.clone())?);
    let verdict: VerdictSlot = Arc::new(Mutex::new(None));
    let verifier = PinningVerifier { system, provider: provider.clone(), pinned, verdict: verdict.clone() };
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let client = |connect: u64| {
        reqwest::Client::builder()
            .tls_backend_preconfigured(config.clone())
            .connect_timeout(std::time::Duration::from_secs(connect))
            .timeout(std::time::Duration::from_secs(600))
            .build()
    };
    Ok((client(15)?, client(4)?, verdict))
}

#[cfg(test)]
mod tests {
    #[test]
    fn fingerprints_are_hex() {
        let f = super::fingerprint(b"certificate");
        assert_eq!(f.len(), 64);
        assert!(f.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    #[test]
    fn post_quantum_first_with_classic_fallback() {
        let groups: Vec<_> = rustls::crypto::aws_lc_rs::default_provider().kx_groups.iter().map(|g| g.name()).collect();
        assert_eq!(groups.first(), Some(&rustls::NamedGroup::X25519MLKEM768), "{groups:?}");
        // DSM's nginx knows only classic groups.
        assert!(groups.contains(&rustls::NamedGroup::X25519) && groups.contains(&rustls::NamedGroup::secp256r1));
    }

    #[test]
    fn the_http_client_builds_with_the_pinning_verifier() {
        super::http_clients(vec!["00".repeat(32)]).unwrap();
    }
}
