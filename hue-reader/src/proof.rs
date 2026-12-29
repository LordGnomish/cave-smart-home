//! The proof that a bridge is ours. rustls asks for it in the handshake, before anything is sent.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::verify_server_cert_signed_by_trust_anchor as check_chain;
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer as Der, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct as Signed, Error, RootCertStore};
use x509_cert::ext::pkix::{SubjectAltName, name::DirectoryString, name::GeneralName::DnsName};
use x509_cert::{Certificate, der, der::Decode, der::oid::db::rfc4519::COMMON_NAME};

type SignatureCheck = Result<HandshakeSignatureValid, Error>;

/// What the owner knows about the bridge: who has signed its certificate, and its number.
#[derive(Debug)]
pub struct Proof {
    pub authority: RootCertStore,
    pub number: String,
    pub algorithms: WebPkiSupportedAlgorithms,
}

impl Proof {
    /// There is exactly one common name, and it is the number of our bridge.
    /// If there are alternative names, each of them is this number too.
    fn names_are_right(&self, leaf: &Der) -> der::Result<bool> {
        let leaf = Certificate::from_der(leaf)?;
        let leaf = leaf.tbs_certificate();
        let is_ours = |name: &str| name.eq_ignore_ascii_case(&self.number);
        let names: Vec<_> = leaf.subject().iter().filter(|part| part.oid == COMMON_NAME).collect();
        let [name] = names[..] else { return Ok(false) };
        let others = leaf.get_extension::<SubjectAltName>()?.map_or(vec![], |found| found.1.0);
        Ok(is_ours(&DirectoryString::try_from(&name.value)?.value())
            && others.iter().all(|other| matches!(other, DnsName(name) if is_ours(name.as_ref()))))
    }
}

impl ServerCertVerifier for Proof {
    fn verify_server_cert(
        &self,
        leaf: &Der,
        between: &[Der],
        _name: &ServerName,
        _ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        // This is webpki: the signatures up to our authority, the time and the use.
        let parsed = leaf.try_into()?;
        check_chain(&parsed, &self.authority, between, now, self.algorithms.all)?;
        match self.names_are_right(leaf) {
            Ok(true) => Ok(ServerCertVerified::assertion()),
            _ => Err(CertificateError::NotValidForName.into()),
        }
    }

    // Everybody can get the certificate. Only these signatures show that the bridge has its key.
    fn verify_tls12_signature(&self, text: &[u8], leaf: &Der, signed: &Signed) -> SignatureCheck {
        verify_tls12_signature(text, leaf, signed, &self.algorithms)
    }

    fn verify_tls13_signature(&self, text: &[u8], leaf: &Der, signed: &Signed) -> SignatureCheck {
        verify_tls13_signature(text, leaf, signed, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}
