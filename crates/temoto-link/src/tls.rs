//! TLS 1.3 with a certificate on both sides and no certificate authority: each side knows the
//! other by its fingerprint.

use std::io;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, Error, ServerConfig,
    SignatureScheme, version,
};
use tokio_rustls::{TlsAcceptor, TlsConnector, client, server};

use crate::ByteStream;
use crate::identity::{Fingerprint, Identity};

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// Lets a phone finish the handshake with any certificate whose key it holds. The caller decides
/// by the fingerprint what an unknown phone may do, which is to pair and nothing else.
#[derive(Debug)]
struct AnyPhone(Arc<CryptoProvider>);

impl ClientCertVerifier for AnyPhone {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.2 is not offered".to_owned()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// Accepts the one desktop with this fingerprint, or any when there is none yet.
#[derive(Debug)]
struct ThisDesktop {
    expected: Option<Fingerprint>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for ThisDesktop {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if self
            .expected
            .is_some_and(|expected| expected != Fingerprint::of(certificate))
        {
            return Err(CertificateError::ApplicationVerificationFailure.into());
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.2 is not offered".to_owned()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// The desktop's side of every connection.
#[derive(Clone)]
pub struct Acceptor(TlsAcceptor);

impl std::fmt::Debug for Acceptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Acceptor").finish_non_exhaustive()
    }
}

impl Acceptor {
    pub fn new(identity: &Identity) -> Result<Self, Error> {
        let provider = provider();
        let config = ServerConfig::builder_with_provider(Arc::clone(&provider))
            .with_protocol_versions(&[&version::TLS13])?
            .with_client_cert_verifier(Arc::new(AnyPhone(provider)))
            .with_single_cert(identity.chain(), identity.key())?;
        Ok(Self(TlsAcceptor::from(Arc::new(config))))
    }

    /// Completes the handshake and tells which phone is on the other end.
    pub async fn accept<S: ByteStream>(
        &self,
        stream: S,
    ) -> io::Result<(server::TlsStream<S>, Fingerprint)> {
        let stream = self.0.accept(stream).await?;
        let phone = peer(stream.get_ref().1.peer_certificates())?;
        Ok((stream, phone))
    }
}

/// The phone's side, used by the test phone. `desktop` is the fingerprint to insist on; without
/// one, the caller must confirm the returned fingerprint before trusting the connection.
pub async fn connect<S: ByteStream>(
    stream: S,
    identity: &Identity,
    desktop: Option<Fingerprint>,
) -> io::Result<(client::TlsStream<S>, Fingerprint)> {
    let provider = provider();
    let config = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_protocol_versions(&[&version::TLS13])
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(ThisDesktop {
            expected: desktop,
            provider,
        }))
        .with_client_auth_cert(identity.chain(), identity.key())
        .map_err(io::Error::other)?;
    let name = ServerName::try_from("temoto").map_err(io::Error::other)?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await?;
    let desktop = peer(stream.get_ref().1.peer_certificates())?;
    Ok((stream, desktop))
}

fn peer(certificates: Option<&[CertificateDer<'_>]>) -> io::Result<Fingerprint> {
    certificates
        .and_then(<[_]>::first)
        .map(Fingerprint::of)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no certificate was shown"))
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, duplex};

    use super::*;

    fn identity() -> Identity {
        Identity::generate().unwrap().0
    }

    #[tokio::test]
    async fn both_sides_learn_who_the_other_is() {
        let (desktop, phone) = (identity(), identity());
        let (near, far) = duplex(4096);
        let acceptor = Acceptor::new(&desktop).unwrap();
        let (served, connected) = tokio::join!(
            acceptor.accept(near),
            connect(far, &phone, Some(desktop.fingerprint()))
        );
        let (mut server, seen_phone) = served.unwrap();
        let (mut client, seen_desktop) = connected.unwrap();
        assert_eq!(seen_phone, phone.fingerprint());
        assert_eq!(seen_desktop, desktop.fingerprint());

        client.write_all(b"hello").await.unwrap();
        client.flush().await.unwrap();
        let mut heard = [0; 5];
        server.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"hello");
    }

    #[tokio::test]
    async fn a_phone_refuses_another_desktop() {
        let (desktop, impostor, phone) = (identity(), identity(), identity());
        let (near, far) = duplex(4096);
        let acceptor = Acceptor::new(&impostor).unwrap();
        let (served, connected) = tokio::join!(
            acceptor.accept(near),
            connect(far, &phone, Some(desktop.fingerprint()))
        );
        assert!(connected.is_err());
        assert!(served.is_err());
    }

    #[tokio::test]
    async fn a_client_without_a_certificate_is_refused() {
        let desktop = identity();
        let (near, far) = duplex(4096);
        let acceptor = Acceptor::new(&desktop).unwrap();
        let provider = provider();
        let config = ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_protocol_versions(&[&version::TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(ThisDesktop {
                expected: None,
                provider,
            }))
            .with_no_client_auth();
        let name = ServerName::try_from("temoto").unwrap();
        let connector = TlsConnector::from(Arc::new(config));
        let (served, _) = tokio::join!(acceptor.accept(near), connector.connect(name, far));
        assert!(served.is_err());
    }
}
