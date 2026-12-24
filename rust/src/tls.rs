//! TLS for the client side (RS1 allows a crate for it: rustls with the ring provider). It checks the
//! certificate chain against the operating system's root certificates plus an optional PEM file
//! (`AISDLC_CA_FILE`, or the one a database connection names), and checks the host name. There is no way to
//! switch the check off. Built with `--no-default-features` the module refuses to connect, nothing else changes.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;

#[cfg(feature = "tls")]
pub struct Tls {
    config: std::sync::Arc<rustls::ClientConfig>,
}

#[cfg(not(feature = "tls"))]
pub struct Tls;

pub enum Stream {
    Plain(TcpStream),
    #[cfg(feature = "tls")]
    Secure(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            #[cfg(feature = "tls")]
            Stream::Secure(s) => match s.read(buf) {
                // a server that closes without close_notify is how many HTTP servers end a response: not an error here,
                // the length of the body is checked by the HTTP layer
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(0),
                other => other,
            },
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            #[cfg(feature = "tls")]
            Stream::Secure(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            #[cfg(feature = "tls")]
            Stream::Secure(s) => s.flush(),
        }
    }
}

// The ring provider's default set has no post-quantum key exchange (rustls marks that as deprecated). It is the
// classic X25519 and P-256 exchange that every server we talk to supports; adding a post-quantum provider is a
// later, separate decision.
#[cfg(feature = "tls")]
#[allow(deprecated)]
fn provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    std::sync::Arc::new(rustls::crypto::ring::default_provider())
}

#[cfg(feature = "tls")]
fn certs(path: &Path) -> Result<Vec<rustls::pki_types::CertificateDer<'static>>, String> {
    use rustls::pki_types::{pem::PemObject, CertificateDer};
    let read = |e| format!("cannot read the certificates of {}: {e}", path.display());
    CertificateDer::pem_file_iter(path).map_err(read)?.map(|c| c.map_err(read)).collect()
}

#[cfg(feature = "tls")]
fn private_key(path: &Path) -> Result<rustls::pki_types::PrivateKeyDer<'static>, String> {
    use rustls::pki_types::{pem::PemObject, PrivateKeyDer};
    PrivateKeyDer::from_pem_file(path).map_err(|e| format!("cannot read the key {}: {e}", path.display()))
}

/// A server that only talks to clients holding a certificate signed by `client_ca`.
#[cfg(feature = "tls")]
pub fn acceptor(cert: &Path, key: &Path, client_ca: &Path) -> Result<std::sync::Arc<rustls::ServerConfig>, String> {
    let mut roots = rustls::RootCertStore::empty();
    for c in certs(client_ca)? {
        roots.add(c).map_err(|e| format!("cannot use a certificate of {}: {e}", client_ca.display()))?;
    }
    let clients = rustls::server::WebPkiClientVerifier::builder_with_provider(std::sync::Arc::new(roots), provider()).build().map_err(|e| format!("the client CA {}: {e}", client_ca.display()))?;
    let config = rustls::ServerConfig::builder_with_provider(provider()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?.with_client_cert_verifier(clients).with_single_cert(certs(cert)?, private_key(key)?).map_err(|e| format!("the server certificate and key do not fit: {e}"))?;
    Ok(std::sync::Arc::new(config))
}

#[cfg(feature = "tls")]
pub fn connector(extra_ca: Option<&Path>) -> Result<Tls, String> {
    connector_with(extra_ca, None)
}

/// `identity` is the client certificate and its key, for a server that asks for one.
#[cfg(feature = "tls")]
pub fn connector_with(extra_ca: Option<&Path>, identity: Option<(&Path, &Path)>) -> Result<Tls, String> {
    let mut roots = rustls::RootCertStore::empty();
    let native = rustls_native_certs::load_native_certs();
    let (added, _) = roots.add_parsable_certificates(native.certs);
    let mut extra = 0;
    if let Some(path) = extra_ca {
        for cert in certs(path).map_err(|e| format!("cannot read the CA file: {e}"))? {
            roots.add(cert).map_err(|e| format!("cannot use a certificate of {}: {e}", path.display()))?;
            extra += 1;
        }
    }
    if added + extra == 0 {
        return Err("no root certificates: this machine has none that can be read; give a PEM file with AISDLC_CA_FILE".into());
    }
    let config = rustls::ClientConfig::builder_with_provider(provider()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?.with_root_certificates(roots);
    let config = match identity {
        Some((cert, key)) => config.with_client_auth_cert(certs(cert)?, private_key(key)?).map_err(|e| format!("the client certificate and key do not fit: {e}"))?,
        None => config.with_no_client_auth(),
    };
    Ok(Tls { config: std::sync::Arc::new(config) })
}

#[cfg(not(feature = "tls"))]
pub fn connector(_: Option<&Path>) -> Result<Tls, String> {
    Err("this aisdlc was built without TLS".into())
}

#[cfg(not(feature = "tls"))]
pub fn connector_with(_: Option<&Path>, _: Option<(&Path, &Path)>) -> Result<Tls, String> {
    Err("this aisdlc was built without TLS".into())
}

/// The connector for ordinary use: system roots, plus the PEM file in `AISDLC_CA_FILE` when set.
pub fn default_connector() -> Result<Tls, String> {
    let extra = std::env::var_os("AISDLC_CA_FILE").map(std::path::PathBuf::from);
    connector(extra.as_deref())
}

/// Run the handshake now, so a bad certificate is reported as that and not as a failed first read.
#[cfg(feature = "tls")]
pub fn wrap(tls: &Tls, mut tcp: TcpStream, host: &str) -> Result<Stream, String> {
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|_| format!("'{host}' is not a valid server name"))?;
    let mut conn = rustls::ClientConnection::new(tls.config.clone(), name).map_err(|e| e.to_string())?;
    while conn.is_handshaking() {
        conn.complete_io(&mut tcp).map_err(|e| format!("TLS to {host} failed: {e}"))?;
    }
    Ok(Stream::Secure(Box::new(rustls::StreamOwned::new(conn, tcp))))
}

#[cfg(not(feature = "tls"))]
pub fn wrap(_: &Tls, _: TcpStream, _: &str) -> Result<Stream, String> {
    Err("this aisdlc was built without TLS".into())
}

/// Certificates for tests, made on the spot: a CA and a server certificate for `names`.
#[cfg(all(test, feature = "tls"))]
pub mod testpki {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use std::sync::Arc;

    pub struct Pki {
        pub ca_pem: String,
        pub chain: Vec<CertificateDer<'static>>,
        pub key: Vec<u8>,
    }

    pub fn make(names: &[&str]) -> Pki {
        let ca_key = KeyPair::generate().unwrap();
        let mut ca_params = CertificateParams::new(vec![]).unwrap();
        ca_params.distinguished_name.push(DnType::CommonName, "aisdlc test CA");
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let leaf_key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap().signed_by(&leaf_key, &ca, &ca_key).unwrap();
        Pki { ca_pem: ca.pem(), chain: vec![leaf.der().clone()], key: leaf_key.serialize_der() }
    }

    #[allow(deprecated)]
    pub fn server_config(p: &Pki) -> Arc<rustls::ServerConfig> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(p.key.clone()));
        Arc::new(rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(p.chain.clone(), key).unwrap())
    }

    pub fn ca_file(p: &Pki, name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("aisdlc-ca-{name}-{}.pem", std::process::id()));
        std::fs::write(&path, &p.ca_pem).unwrap();
        path
    }

    /// Accept one TLS connection and run `serve` on it; returns the port and the thread.
    pub fn serve_once(p: &Pki, serve: impl FnOnce(&mut rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>) + Send + 'static) -> (u16, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let config = server_config(p);
        let handle = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let conn = rustls::ServerConnection::new(config).unwrap();
            let mut tls = rustls::StreamOwned::new(conn, tcp);
            serve(&mut tls);
        });
        (port, handle)
    }
}

#[cfg(all(test, feature = "tls"))]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tcp(port: u16) -> TcpStream {
        let t = TcpStream::connect(("127.0.0.1", port)).unwrap();
        t.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        t
    }

    fn echo(s: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>) {
        let mut buf = [0u8; 64];
        if let Ok(n) = s.read(&mut buf) {
            let _ = s.write_all(&buf[..n]);
            let _ = s.flush();
        }
    }

    #[test]
    fn a_trusted_certificate_for_the_right_name_works() {
        let pki = testpki::make(&["localhost"]);
        let ca = testpki::ca_file(&pki, "ok");
        let (port, server) = testpki::serve_once(&pki, echo);
        let mut s = wrap(&connector(Some(&ca)).unwrap(), tcp(port), "localhost").unwrap();
        s.write_all(b"ping").unwrap();
        let mut buf = [0u8; 4];
        s.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"ping");
        server.join().unwrap();
    }

    #[test]
    fn a_certificate_nobody_trusts_is_refused() {
        let pki = testpki::make(&["localhost"]);
        let (port, server) = testpki::serve_once(&pki, echo);
        // the system roots do not know the test CA; the CA file is not given
        let e = wrap(&connector(Some(&testpki::ca_file(&testpki::make(&["x"]), "other"))).unwrap(), tcp(port), "localhost").err().unwrap();
        assert!(e.contains("TLS to localhost failed") && e.to_lowercase().contains("certificate"), "{e}");
        let _ = server.join();
    }

    #[test]
    fn a_certificate_for_another_name_is_refused() {
        let pki = testpki::make(&["other.example"]);
        let ca = testpki::ca_file(&pki, "name");
        let (port, server) = testpki::serve_once(&pki, echo);
        let e = wrap(&connector(Some(&ca)).unwrap(), tcp(port), "localhost").err().unwrap();
        assert!(e.contains("TLS to localhost failed"), "{e}");
        let _ = server.join();
    }

    #[test]
    fn an_ip_address_needs_an_ip_in_the_certificate() {
        let pki = testpki::make(&["127.0.0.1"]);
        let ca = testpki::ca_file(&pki, "ip");
        let (port, server) = testpki::serve_once(&pki, echo);
        assert!(wrap(&connector(Some(&ca)).unwrap(), tcp(port), "127.0.0.1").is_ok());
        server.join().unwrap();
    }

    #[test]
    fn a_server_that_does_not_speak_tls_fails_cleanly() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\n\r\nplain");
        });
        let pki = testpki::make(&["localhost"]);
        let e = wrap(&connector(Some(&testpki::ca_file(&pki, "plain"))).unwrap(), tcp(port), "localhost").err().unwrap();
        assert!(e.contains("TLS to localhost failed"), "{e}");
        t.join().unwrap();
    }

    #[test]
    fn bad_ca_files_and_names_are_errors() {
        assert!(connector(Some(Path::new("/definitely/not/here.pem"))).err().unwrap().contains("cannot read the CA file"));
        let junk = std::env::temp_dir().join(format!("aisdlc-junk-{}.pem", std::process::id()));
        std::fs::write(&junk, "-----BEGIN CERTIFICATE-----\n!!!notbase64\n-----END CERTIFICATE-----\n").unwrap();
        assert!(connector(Some(&junk)).is_err());
        let pki = testpki::make(&["localhost"]);
        let c = connector(Some(&testpki::ca_file(&pki, "name2"))).unwrap();
        assert!(wrap(&c, tcp_dead(), "not a name!").is_err());
    }

    fn tcp_dead() -> TcpStream {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let t = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        std::mem::forget(l);
        t
    }
}
