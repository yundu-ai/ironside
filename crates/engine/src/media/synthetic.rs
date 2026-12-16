use std::collections::BTreeMap;

use ironside_core::semantic::{
    MediaCapabilityMatrix, MediaCommand, MediaFrame, MediaMetadata, MediaPlaybackState,
    MediaProvider, MediaProviderError, MediaTrackData, SemanticKey, WebVttCue,
};

use super::playback::MediaPlaybackMachine;

pub const DEFAULT_SYNTHETIC_WIDTH: u32 = 160;
pub const DEFAULT_SYNTHETIC_HEIGHT: u32 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameSignature {
    src_hash: u64,
    playback_state: MediaPlaybackState,
    current_time_ms: u64,
    duration_ms: Option<u64>,
    muted: bool,
    volume_bits: u32,
}

impl FrameSignature {
    fn from_metadata(meta: &MediaMetadata) -> Self {
        Self {
            src_hash: fnv1a_hash(meta.src.as_bytes()),
            playback_state: meta.playback_state,
            current_time_ms: meta.current_time_ms,
            duration_ms: meta.duration_ms,
            muted: meta.muted,
            volume_bits: meta.volume.to_bits(),
        }
    }
}

struct SyntheticSession {
    machine: MediaPlaybackMachine,
    last_signature: Option<FrameSignature>,
}

/// Offline deterministic RGBA8 `MediaProvider` with no external decoder dependencies; emits a new frame only when playback metadata changes.
pub struct SyntheticMediaProvider {
    frame_width: u32,
    frame_height: u32,
    sessions: BTreeMap<SemanticKey, SyntheticSession>,
}

impl Default for SyntheticMediaProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntheticMediaProvider {
    pub fn new() -> Self {
        Self {
            frame_width: DEFAULT_SYNTHETIC_WIDTH,
            frame_height: DEFAULT_SYNTHETIC_HEIGHT,
            sessions: BTreeMap::new(),
        }
    }

    /// Creates a provider with custom frame dimensions, clamped to a minimum of 16x16 pixels.
    pub fn with_frame_size(width: u32, height: u32) -> Self {
        Self {
            frame_width: width.max(16),
            frame_height: height.max(16),
            sessions: BTreeMap::new(),
        }
    }

    pub const fn frame_size(&self) -> (u32, u32) {
        (self.frame_width, self.frame_height)
    }

    pub fn session_keys(&self) -> Vec<SemanticKey> {
        self.sessions.keys().cloned().collect()
    }
}

impl MediaProvider for SyntheticMediaProvider {
    fn name(&self) -> &'static str {
        "synthetic"
    }

    fn capabilities(&self) -> MediaCapabilityMatrix {
        MediaCapabilityMatrix::gpu_with_media_provider()
    }

    fn open(
        &mut self,
        key: &SemanticKey,
        initial: MediaMetadata,
    ) -> Result<MediaMetadata, MediaProviderError> {
        let machine = MediaPlaybackMachine::new(initial);
        let meta = machine.metadata().clone();
        self.sessions.insert(
            key.clone(),
            SyntheticSession {
                machine,
                last_signature: None,
            },
        );
        Ok(meta)
    }

    fn apply_command(
        &mut self,
        key: &SemanticKey,
        cmd: MediaCommand,
    ) -> Result<MediaMetadata, MediaProviderError> {
        let session = self
            .sessions
            .get_mut(key)
            .ok_or_else(|| MediaProviderError::SessionNotFound { key: key.clone() })?;
        Ok(session.machine.apply_command(cmd)?.clone())
    }

    fn advance(
        &mut self,
        key: &SemanticKey,
        delta_ms: u64,
    ) -> Result<MediaMetadata, MediaProviderError> {
        let session = self
            .sessions
            .get_mut(key)
            .ok_or_else(|| MediaProviderError::SessionNotFound { key: key.clone() })?;
        Ok(session.machine.advance(delta_ms).clone())
    }

    fn metadata(&self, key: &SemanticKey) -> Option<&MediaMetadata> {
        self.sessions.get(key).map(|s| s.machine.metadata())
    }

    fn active_cue(&self, key: &SemanticKey) -> Option<(&MediaTrackData, &WebVttCue)> {
        self.sessions.get(key).and_then(|s| s.machine.active_cue())
    }

    fn poll_video_frame(
        &mut self,
        key: &SemanticKey,
    ) -> Result<Option<MediaFrame>, MediaProviderError> {
        let session = self
            .sessions
            .get_mut(key)
            .ok_or_else(|| MediaProviderError::SessionNotFound { key: key.clone() })?;
        let meta = session.machine.metadata();
        let sig = FrameSignature::from_metadata(meta);
        if session.last_signature == Some(sig) {
            return Ok(None);
        }

        let rgba = generate_deterministic_rgba(self.frame_width, self.frame_height, meta, sig);
        let frame = MediaFrame::new(
            self.frame_width,
            self.frame_height,
            meta.current_time_ms,
            rgba,
        )?;
        session.last_signature = Some(sig);
        Ok(Some(frame))
    }

    fn close(&mut self, key: &SemanticKey) {
        self.sessions.remove(key);
    }
}

fn generate_deterministic_rgba(
    width: u32,
    height: u32,
    meta: &MediaMetadata,
    sig: FrameSignature,
) -> Vec<u8> {
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];

    let status_color = match meta.playback_state {
        MediaPlaybackState::Idle => [70, 82, 102, 255],
        MediaPlaybackState::Playing => [35, 195, 95, 255],
        MediaPlaybackState::Paused => [235, 175, 40, 255],
        MediaPlaybackState::Buffering => [80, 150, 240, 255],
        MediaPlaybackState::Ended => [190, 65, 90, 255],
    };

    let bucket = meta.current_time_ms / 250;
    let seed = sig
        .src_hash
        .wrapping_add(bucket.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let body_r = 40 + ((seed & 0xff) as u8 % 150);
    let body_g = 40 + (((seed >> 8) & 0xff) as u8 % 150);
    let body_b = 40 + (((seed >> 16) & 0xff) as u8 % 150);
    let body_color = [body_r, body_g, body_b, 255];

    let progress = match meta.duration_ms {
        Some(dur) if dur > 0 => (meta.current_time_ms as f64 / dur as f64).clamp(0.0, 1.0),
        _ => ((meta.current_time_ms % 10_000) as f64) / 10_000.0,
    };

    let status_band_h = (height / 5).max(3);
    let progress_band_h = (height / 6).max(3);
    let progress_y = height.saturating_sub(progress_band_h);

    let marker_x = ((progress * f64::from(width.saturating_sub(4))) as u32).min(width - 1);
    let marker_w = (width / 16).max(3);
    let filled_w = (progress * f64::from(width)).round() as u32;
    let progress_fill = if meta.muted {
        [140, 140, 140, 255]
    } else {
        let vol = (meta.volume.clamp(0.0, 1.0) * 200.0) as u8;
        [55, 150u8.saturating_add(vol / 2), 255, 255]
    };
    let progress_bg = [28, 34, 44, 255];
    let marker_color = [250, 250, 250, 255];

    for y in 0..height {
        for x in 0..width {
            let pixel = if y < status_band_h {
                status_color
            } else if y >= progress_y {
                if x < filled_w {
                    progress_fill
                } else {
                    progress_bg
                }
            } else if x >= marker_x && x < marker_x.saturating_add(marker_w) {
                marker_color
            } else {
                body_color
            };
            let idx = ((y * width + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&pixel);
        }
    }

    rgba
}

fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
