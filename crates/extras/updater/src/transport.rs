//! Abstract HTTPS transport boundary and deterministic in-memory simulation transport.

use std::collections::BTreeMap;

use super::state::UpdaterError;

/// Manifest JSON document paired with its detached hex-encoded Ed25519 signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedManifest {
    pub manifest_json: String,
    pub signature_ed25519: String,
}

/// Abstract HTTPS transport boundary allowing deterministic offline simulation in tests.
///
/// [`super::AppUpdater`] always validates `https://` URLs before invoking any transport method.
pub trait UpdateTransport {
    fn fetch_manifest(&self, manifest_url: &str) -> Result<SignedManifest, UpdaterError>;

    fn download_artifact(&self, artifact_url: &str) -> Result<Vec<u8>, UpdaterError>;
}

/// Deterministic in-memory [`UpdateTransport`] for offline end-to-end updater verification.
#[derive(Debug, Clone, Default)]
pub struct MemoryUpdateTransport {
    manifests: BTreeMap<String, Result<SignedManifest, String>>,
    artifacts: BTreeMap<String, Result<Vec<u8>, String>>,
}

impl MemoryUpdateTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_manifest(mut self, url: impl Into<String>, manifest: SignedManifest) -> Self {
        self.manifests.insert(url.into(), Ok(manifest));
        self
    }

    pub fn with_manifest_error(
        mut self,
        url: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        self.manifests.insert(url.into(), Err(reason.into()));
        self
    }

    pub fn with_artifact(mut self, url: impl Into<String>, payload: Vec<u8>) -> Self {
        self.artifacts.insert(url.into(), Ok(payload));
        self
    }

    pub fn with_artifact_error(
        mut self,
        url: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        self.artifacts.insert(url.into(), Err(reason.into()));
        self
    }
}

impl UpdateTransport for MemoryUpdateTransport {
    fn fetch_manifest(&self, manifest_url: &str) -> Result<SignedManifest, UpdaterError> {
        match self.manifests.get(manifest_url) {
            Some(Ok(signed)) => Ok(signed.clone()),
            Some(Err(reason)) => Err(UpdaterError::TransportFailed {
                url: manifest_url.to_string(),
                reason: reason.clone(),
            }),
            None => Err(UpdaterError::TransportFailed {
                url: manifest_url.to_string(),
                reason: "manifest URL not registered in transport".to_string(),
            }),
        }
    }

    fn download_artifact(&self, artifact_url: &str) -> Result<Vec<u8>, UpdaterError> {
        match self.artifacts.get(artifact_url) {
            Some(Ok(bytes)) => Ok(bytes.clone()),
            Some(Err(reason)) => Err(UpdaterError::TransportFailed {
                url: artifact_url.to_string(),
                reason: reason.clone(),
            }),
            None => Err(UpdaterError::TransportFailed {
                url: artifact_url.to_string(),
                reason: "artifact URL not registered in transport".to_string(),
            }),
        }
    }
}
