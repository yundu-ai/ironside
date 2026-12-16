use ironside_core::semantic::{
    MediaCommand, MediaMetadata, MediaPlaybackState, MediaProviderError, MediaTrackData, WebVttCue,
};

/// Deterministic media playback state machine driven solely by explicit `advance(delta_ms)` ticks (no wall-clock dependency).
#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlaybackMachine {
    metadata: MediaMetadata,
}

impl MediaPlaybackMachine {
    /// Creates a state machine, clamping `volume` to `[0.0, 1.0]` (non-finite defaults to `1.0`) and `current_time_ms` to `duration_ms`.
    pub fn new(mut initial: MediaMetadata) -> Self {
        initial.volume = if initial.volume.is_finite() {
            initial.volume.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if let Some(duration) = initial.duration_ms {
            initial.current_time_ms = initial.current_time_ms.min(duration);
        }
        Self { metadata: initial }
    }

    pub fn metadata(&self) -> &MediaMetadata {
        &self.metadata
    }

    pub fn apply_command(
        &mut self,
        cmd: MediaCommand,
    ) -> Result<&MediaMetadata, MediaProviderError> {
        match cmd {
            MediaCommand::Play => {
                if self.metadata.playback_state == MediaPlaybackState::Ended {
                    self.metadata.current_time_ms = 0;
                }
                self.metadata.playback_state = MediaPlaybackState::Playing;
            }
            MediaCommand::Pause => {
                if matches!(
                    self.metadata.playback_state,
                    MediaPlaybackState::Playing | MediaPlaybackState::Buffering
                ) {
                    self.metadata.playback_state = MediaPlaybackState::Paused;
                }
            }
            MediaCommand::Seek { position_ms } => {
                let clamped = self
                    .metadata
                    .duration_ms
                    .map_or(position_ms, |dur| position_ms.min(dur));
                self.metadata.current_time_ms = clamped;
                match self.metadata.playback_state {
                    MediaPlaybackState::Ended
                        if self.metadata.duration_ms.is_none_or(|dur| clamped < dur) =>
                    {
                        self.metadata.playback_state = MediaPlaybackState::Paused;
                    }
                    MediaPlaybackState::Playing
                        if self.metadata.duration_ms.is_some_and(|dur| clamped >= dur) =>
                    {
                        self.metadata.playback_state = MediaPlaybackState::Ended;
                    }
                    _ => {}
                }
            }
            MediaCommand::SetVolume { volume, muted } => {
                if !volume.is_finite() {
                    return Err(MediaProviderError::InvalidCommand {
                        reason: "volume must be finite".into(),
                    });
                }
                self.metadata.volume = volume.clamp(0.0, 1.0);
                if let Some(flag) = muted {
                    self.metadata.muted = flag;
                }
            }
            MediaCommand::SelectTrack { track_id } => match track_id {
                None => {
                    for track in &mut self.metadata.tracks {
                        track.active = false;
                    }
                }
                Some(target_id) => {
                    let target_kind = self
                        .metadata
                        .tracks
                        .iter()
                        .find(|track| track.id == target_id)
                        .map(|track| track.kind)
                        .ok_or_else(|| MediaProviderError::InvalidCommand {
                            reason: format!("unknown media track `{target_id}`"),
                        })?;
                    for track in &mut self.metadata.tracks {
                        if track.kind == target_kind {
                            track.active = track.id == target_id;
                        }
                    }
                }
            },
        }
        Ok(&self.metadata)
    }

    /// Advances `current_time_ms` by `delta_ms` only while `Playing`, transitioning to `Ended` at `duration_ms`.
    pub fn advance(&mut self, delta_ms: u64) -> &MediaMetadata {
        if self.metadata.playback_state != MediaPlaybackState::Playing {
            return &self.metadata;
        }
        let next = self.metadata.current_time_ms.saturating_add(delta_ms);
        if let Some(duration) = self.metadata.duration_ms {
            if next >= duration {
                self.metadata.current_time_ms = duration;
                self.metadata.playback_state = MediaPlaybackState::Ended;
            } else {
                self.metadata.current_time_ms = next;
            }
        } else {
            self.metadata.current_time_ms = next;
        }
        &self.metadata
    }

    pub fn active_cue(&self) -> Option<(&MediaTrackData, &WebVttCue)> {
        let now = self.metadata.current_time_ms;
        self.metadata
            .tracks
            .iter()
            .filter(|track| track.active)
            .find_map(|track| track.active_cue_at(now).map(|cue| (track, cue)))
    }

    pub fn fallback_summary(&self, media_kind: &str) -> String {
        self.metadata.fallback_summary(media_kind)
    }
}
