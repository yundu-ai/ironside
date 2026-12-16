//! Deterministic media playback state machine, offline synthetic frame provider, texture ID registry, and backend registry.

mod playback;
mod registry;
mod synthetic;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use ironside_core::semantic::{
    MediaCapabilityMatrix, MediaCommand, MediaFrame, MediaMetadata, MediaProvider,
    MediaProviderError, MediaTrackData, SemanticKey, WebVttCue,
};

pub use playback::MediaPlaybackMachine;
pub use registry::{MAX_EXTERNAL_MEDIA_IMAGE_ID, MediaTextureRegistry};
pub use synthetic::{DEFAULT_SYNTHETIC_HEIGHT, DEFAULT_SYNTHETIC_WIDTH, SyntheticMediaProvider};

/// Plugin extension-point name for external media decoder providers.
pub const MEDIA_PROVIDER_EXTENSION_POINT: &str = "media.provider";

pub type MediaProviderBox = Box<dyn MediaProvider>;

pub type MediaProviderFactory = Box<dyn Fn() -> MediaProviderBox + Send + Sync>;

/// Fallback `MediaProvider` that runs playback and subtitle state without decoding, reporting `FallbackSummary` and emitting no video frames.
#[derive(Default)]
pub struct NoopMediaProvider {
    sessions: BTreeMap<SemanticKey, MediaPlaybackMachine>,
}

impl NoopMediaProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

impl MediaProvider for NoopMediaProvider {
    fn name(&self) -> &'static str {
        "noop"
    }

    fn capabilities(&self) -> MediaCapabilityMatrix {
        MediaCapabilityMatrix::headless_or_terminal()
    }

    fn open(
        &mut self,
        key: &SemanticKey,
        initial: MediaMetadata,
    ) -> Result<MediaMetadata, MediaProviderError> {
        let machine = MediaPlaybackMachine::new(initial);
        let meta = machine.metadata().clone();
        self.sessions.insert(key.clone(), machine);
        Ok(meta)
    }

    fn apply_command(
        &mut self,
        key: &SemanticKey,
        cmd: MediaCommand,
    ) -> Result<MediaMetadata, MediaProviderError> {
        let machine = self
            .sessions
            .get_mut(key)
            .ok_or_else(|| MediaProviderError::SessionNotFound { key: key.clone() })?;
        Ok(machine.apply_command(cmd)?.clone())
    }

    fn advance(
        &mut self,
        key: &SemanticKey,
        delta_ms: u64,
    ) -> Result<MediaMetadata, MediaProviderError> {
        let machine = self
            .sessions
            .get_mut(key)
            .ok_or_else(|| MediaProviderError::SessionNotFound { key: key.clone() })?;
        Ok(machine.advance(delta_ms).clone())
    }

    fn metadata(&self, key: &SemanticKey) -> Option<&MediaMetadata> {
        self.sessions.get(key).map(MediaPlaybackMachine::metadata)
    }

    fn active_cue(&self, key: &SemanticKey) -> Option<(&MediaTrackData, &WebVttCue)> {
        self.sessions
            .get(key)
            .and_then(MediaPlaybackMachine::active_cue)
    }

    fn poll_video_frame(
        &mut self,
        key: &SemanticKey,
    ) -> Result<Option<MediaFrame>, MediaProviderError> {
        if !self.sessions.contains_key(key) {
            return Err(MediaProviderError::SessionNotFound { key: key.clone() });
        }
        Ok(None)
    }

    fn close(&mut self, key: &SemanticKey) {
        self.sessions.remove(key);
    }
}

/// Registry of `MediaProvider` factories, pre-populated with built-in `"noop"` and `"synthetic"` backends.
pub struct MediaBackendRegistry {
    factories: BTreeMap<String, MediaProviderFactory>,
}

impl Default for MediaBackendRegistry {
    fn default() -> Self {
        Self::with_builtin_backends()
    }
}

impl MediaBackendRegistry {
    pub fn with_builtin_backends() -> Self {
        let mut reg = Self {
            factories: BTreeMap::new(),
        };
        reg.register("noop", || Box::new(NoopMediaProvider::new()));
        reg.register("synthetic", || Box::new(SyntheticMediaProvider::new()));
        reg
    }

    pub fn register<F>(&mut self, name: impl Into<String>, factory: F)
    where
        F: Fn() -> MediaProviderBox + Send + Sync + 'static,
    {
        self.factories.insert(name.into(), Box::new(factory));
    }

    pub fn create(&self, name: &str) -> Option<MediaProviderBox> {
        self.factories.get(name).map(|factory| factory())
    }

    /// Returns registered backend names in lexicographical order.
    pub fn available_backends(&self) -> Vec<&str> {
        self.factories.keys().map(String::as_str).collect()
    }
}
