//! Real synchronous TLS 1.3 / HTTPS [`UpdateTransport`] built on `std::net::TcpStream` +
//! `rustls` (`ring` provider) + `webpki-roots` with zero async runtime dependency.

mod codec;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::crypto::CryptoProvider;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

use super::state::UpdaterError;
use super::transport::{SignedManifest, UpdateTransport};

use codec::{
    HttpResponse, ParsedHttpsUrl, format_http_get_request, is_redirect_status, parse_https_url,
    read_http_response, resolve_redirect_url, sibling_signature_url,
};

const MAX_SIGNATURE_BYTES: usize = 1024;

/// Tunable limits and timeouts for [`HttpsUpdateTransport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpsTransportConfig {
    pub connect_timeout: Duration,
    pub io_timeout: Duration,
    pub max_manifest_bytes: usize,
    pub max_artifact_bytes: usize,
    pub max_redirects: usize,
    pub user_agent: String,
}

impl Default for HttpsTransportConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(15),
            io_timeout: Duration::from_secs(30),
            max_manifest_bytes: 4 * 1024 * 1024,
            max_artifact_bytes: 512 * 1024 * 1024,
            max_redirects: 5,
            user_agent: "ironside-updater/0.6".to_string(),
        }
    }
}

impl HttpsTransportConfig {
    pub const fn with_connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    pub const fn with_io_timeout(mut self, timeout: Duration) -> Self {
        self.io_timeout = timeout;
        self
    }

    pub const fn with_max_manifest_bytes(mut self, max_bytes: usize) -> Self {
        self.max_manifest_bytes = max_bytes;
        self
    }

    pub const fn with_max_artifact_bytes(mut self, max_bytes: usize) -> Self {
        self.max_artifact_bytes = max_bytes;
        self
    }

    pub const fn with_max_redirects(mut self, max_redirects: usize) -> Self {
        self.max_redirects = max_redirects;
        self
    }

    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }
}

/// Native synchronous Rust TLS 1.3 [`UpdateTransport`] enforcing strict HTTPS-only requests,
/// strict HTTPS-only redirects, configurable timeouts, and bounded response sizes.
#[derive(Debug, Clone)]
pub struct HttpsUpdateTransport {
    tls_config: Arc<ClientConfig>,
    config: HttpsTransportConfig,
}

pub(super) fn tls_crypto_provider() -> Arc<CryptoProvider> {
    if let Some(installed) = CryptoProvider::get_default() {
        return Arc::clone(installed);
    }
    // Fall back to the workspace-locked pure-Rust/ring provider (no aws-lc-rs / CMake build dep).
    #[allow(deprecated)]
    Arc::new(rustls::crypto::ring::default_provider())
}

impl HttpsUpdateTransport {
    /// Builds the default Mozilla/WebPKI root certificate store (`webpki-roots`).
    pub fn default_root_cert_store() -> RootCertStore {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        roots
    }

    /// Creates an [`HttpsUpdateTransport`] using `webpki-roots` and default timeouts/limits.
    pub fn new() -> Result<Self, UpdaterError> {
        Self::with_config(HttpsTransportConfig::default())
    }

    /// Creates an [`HttpsUpdateTransport`] using `webpki-roots` and custom [`HttpsTransportConfig`].
    pub fn with_config(config: HttpsTransportConfig) -> Result<Self, UpdaterError> {
        Self::with_root_certs(Self::default_root_cert_store(), config)
    }

    /// Creates an [`HttpsUpdateTransport`] using a caller-supplied [`RootCertStore`] (for
    /// enterprise private CAs or loopback TLS integration tests).
    pub fn with_root_certs(
        root_store: RootCertStore,
        config: HttpsTransportConfig,
    ) -> Result<Self, UpdaterError> {
        let tls_config = ClientConfig::builder_with_provider(tls_crypto_provider())
            .with_safe_default_protocol_versions()
            .map_err(|e| UpdaterError::TransportFailed {
                url: "https://".to_string(),
                reason: format!("failed to initialize rustls TLS config: {e}"),
            })?
            .with_root_certificates(root_store)
            .with_no_client_auth();
        Ok(Self {
            tls_config: Arc::new(tls_config),
            config,
        })
    }

    pub fn config(&self) -> &HttpsTransportConfig {
        &self.config
    }

    fn get(&self, initial_url: &str, max_body_bytes: usize) -> Result<HttpResponse, UpdaterError> {
        let mut current_url = initial_url.to_string();

        for hop in 0..=self.config.max_redirects {
            let parsed = parse_https_url(&current_url)?;
            let resp = self.execute_single_get(&current_url, &parsed, max_body_bytes)?;

            if is_redirect_status(resp.status) {
                if hop >= self.config.max_redirects {
                    return Err(UpdaterError::TransportFailed {
                        url: current_url,
                        reason: format!(
                            "exceeded maximum redirect limit ({})",
                            self.config.max_redirects
                        ),
                    });
                }
                let location =
                    resp.headers
                        .get("location")
                        .ok_or_else(|| UpdaterError::TransportFailed {
                            url: current_url.clone(),
                            reason: format!(
                                "HTTP {} redirect missing Location header",
                                resp.status
                            ),
                        })?;
                current_url = resolve_redirect_url(&parsed, location)?;
                continue;
            }

            if resp.status == 200 {
                return Ok(resp);
            }
            return Err(UpdaterError::TransportFailed {
                url: current_url,
                reason: format!("unexpected HTTP status {}", resp.status),
            });
        }

        Err(UpdaterError::TransportFailed {
            url: current_url,
            reason: "redirect loop aborted".to_string(),
        })
    }

    fn execute_single_get(
        &self,
        url: &str,
        parsed: &ParsedHttpsUrl,
        max_body_bytes: usize,
    ) -> Result<HttpResponse, UpdaterError> {
        let addrs = resolve_socket_addrs(url, parsed)?;
        let tcp = connect_any(url, &addrs, self.config.connect_timeout)?;
        let _ = tcp.set_read_timeout(Some(self.config.io_timeout));
        let _ = tcp.set_write_timeout(Some(self.config.io_timeout));
        let _ = tcp.set_nodelay(true);

        let conn = ClientConnection::new(Arc::clone(&self.tls_config), parsed.server_name.clone())
            .map_err(|e| UpdaterError::TransportFailed {
                url: url.to_string(),
                reason: format!("TLS client connection setup failed: {e}"),
            })?;
        let mut tls_stream = StreamOwned::new(conn, tcp);

        let req = format_http_get_request(parsed, &self.config.user_agent);
        tls_stream
            .write_all(req.as_bytes())
            .and_then(|()| tls_stream.flush())
            .map_err(|e| UpdaterError::TransportFailed {
                url: url.to_string(),
                reason: format!("TLS handshake or request write failed: {e}"),
            })?;

        read_http_response(&mut tls_stream, url, max_body_bytes)
    }
}

fn resolve_socket_addrs(
    url: &str,
    parsed: &ParsedHttpsUrl,
) -> Result<Vec<SocketAddr>, UpdaterError> {
    let addrs: Vec<SocketAddr> = (parsed.host.as_str(), parsed.port)
        .to_socket_addrs()
        .map_err(|e| UpdaterError::TransportFailed {
            url: url.to_string(),
            reason: format!("DNS resolution failed for `{}`: {e}", parsed.host),
        })?
        .collect();
    if addrs.is_empty() {
        return Err(UpdaterError::TransportFailed {
            url: url.to_string(),
            reason: format!("DNS resolved zero addresses for `{}`", parsed.host),
        });
    }
    Ok(addrs)
}

fn connect_any(
    url: &str,
    addrs: &[SocketAddr],
    timeout: Duration,
) -> Result<TcpStream, UpdaterError> {
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(addr, timeout) {
            Ok(stream) => return Ok(stream),
            Err(err) => last_err = Some(err),
        }
    }
    Err(UpdaterError::TransportFailed {
        url: url.to_string(),
        reason: format!(
            "TCP connection failed: {}",
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no reachable address".to_string())
        ),
    })
}

impl UpdateTransport for HttpsUpdateTransport {
    fn fetch_manifest(&self, manifest_url: &str) -> Result<SignedManifest, UpdaterError> {
        let resp = self.get(manifest_url, self.config.max_manifest_bytes)?;
        let manifest_json =
            String::from_utf8(resp.body).map_err(|e| UpdaterError::InvalidManifest {
                reason: format!("manifest payload is not valid UTF-8: {e}"),
            })?;

        let signature_ed25519 = match resp
            .headers
            .get("x-ironside-signature-ed25519")
            .or_else(|| resp.headers.get("x-signature-ed25519"))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            Some(sig) => sig.to_string(),
            None => {
                let sig_url = sibling_signature_url(manifest_url);
                let sig_resp = self.get(&sig_url, MAX_SIGNATURE_BYTES)?;
                let sig_str = String::from_utf8(sig_resp.body).map_err(|e| {
                    UpdaterError::InvalidSignature {
                        context: format!("manifest signature file is not valid UTF-8: {e}"),
                    }
                })?;
                sig_str.trim().to_string()
            }
        };

        Ok(SignedManifest {
            manifest_json,
            signature_ed25519,
        })
    }

    fn download_artifact(&self, artifact_url: &str) -> Result<Vec<u8>, UpdaterError> {
        Ok(self.get(artifact_url, self.config.max_artifact_bytes)?.body)
    }
}
