use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::key::SemanticKey;
use super::media::{
    ACTION_MEDIA_PAUSE, ACTION_MEDIA_PLAY, ACTION_MEDIA_SEEK, ACTION_MEDIA_SELECT_TRACK,
    ACTION_MEDIA_SET_VOLUME, MediaCapabilityMatrix, MediaMetadata, MediaTrackData, WebVttCue,
};

/// Single video frame in straight-alpha RGBA8 layout (`width * height * 4` bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFrame {
    pub width: u32,
    pub height: u32,
    pub pts_ms: u64,
    pub rgba: Vec<u8>,
}

impl MediaFrame {
    /// Constructs and validates an RGBA8 frame, requiring non-zero dimensions and
    /// `rgba.len() == width * height * 4`.
    pub fn new(
        width: u32,
        height: u32,
        pts_ms: u64,
        rgba: Vec<u8>,
    ) -> Result<Self, MediaProviderError> {
        let frame = Self {
            width,
            height,
            pts_ms,
            rgba,
        };
        frame.validate()?;
        Ok(frame)
    }

    pub fn validate(&self) -> Result<(), MediaProviderError> {
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if self.width == 0 || self.height == 0 || expected != Some(self.rgba.len()) {
            return Err(MediaProviderError::InvalidFrame {
                width: self.width,
                height: self.height,
                actual_len: self.rgba.len(),
            });
        }
        Ok(())
    }
}

/// Typed media control command corresponding 1:1 to the `ACTION_MEDIA_*` action set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaCommand {
    Play,
    Pause,
    Seek {
        position_ms: u64,
    },
    SetVolume {
        volume: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        muted: Option<bool>,
    },
    SelectTrack {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_id: Option<String>,
    },
}

impl MediaCommand {
    pub fn from_action(action: &str, params: &Value) -> Result<Self, MediaProviderError> {
        match action {
            ACTION_MEDIA_PLAY => {
                expect_object(action, params)?;
                Ok(Self::Play)
            }
            ACTION_MEDIA_PAUSE => {
                expect_object(action, params)?;
                Ok(Self::Pause)
            }
            ACTION_MEDIA_SEEK => {
                let obj = expect_object(action, params)?;
                let position_ms = obj.get("position_ms").and_then(Value::as_u64).ok_or_else(
                    || MediaProviderError::InvalidCommand {
                        reason: format!(
                            "{ACTION_MEDIA_SEEK} requires non-negative integer field `position_ms`"
                        ),
                    },
                )?;
                Ok(Self::Seek { position_ms })
            }
            ACTION_MEDIA_SET_VOLUME => {
                let obj = expect_object(action, params)?;
                let raw_volume = obj.get("volume").and_then(Value::as_f64).ok_or_else(|| {
                    MediaProviderError::InvalidCommand {
                        reason: format!(
                            "{ACTION_MEDIA_SET_VOLUME} requires numeric field `volume`"
                        ),
                    }
                })?;
                let volume = raw_volume as f32;
                if !volume.is_finite() {
                    return Err(MediaProviderError::InvalidCommand {
                        reason: format!("{ACTION_MEDIA_SET_VOLUME} field `volume` must be finite"),
                    });
                }
                let muted = match obj.get("muted") {
                    None | Some(Value::Null) => None,
                    Some(Value::Bool(flag)) => Some(*flag),
                    Some(_) => {
                        return Err(MediaProviderError::InvalidCommand {
                            reason: format!(
                                "{ACTION_MEDIA_SET_VOLUME} field `muted` must be boolean"
                            ),
                        });
                    }
                };
                Ok(Self::SetVolume { volume, muted })
            }
            ACTION_MEDIA_SELECT_TRACK => {
                let obj = expect_object(action, params)?;
                let track_id = match obj.get("track_id") {
                    Some(Value::String(id)) => Some(id.clone()),
                    Some(Value::Null) => None,
                    None => {
                        return Err(MediaProviderError::InvalidCommand {
                            reason: format!(
                                "{ACTION_MEDIA_SELECT_TRACK} requires field `track_id` (string or null)"
                            ),
                        });
                    }
                    Some(_) => {
                        return Err(MediaProviderError::InvalidCommand {
                            reason: format!(
                                "{ACTION_MEDIA_SELECT_TRACK} field `track_id` must be string or null"
                            ),
                        });
                    }
                };
                Ok(Self::SelectTrack { track_id })
            }
            other => Err(MediaProviderError::UnsupportedAction {
                action: other.to_string(),
            }),
        }
    }

    pub const fn action_name(&self) -> &'static str {
        match self {
            Self::Play => ACTION_MEDIA_PLAY,
            Self::Pause => ACTION_MEDIA_PAUSE,
            Self::Seek { .. } => ACTION_MEDIA_SEEK,
            Self::SetVolume { .. } => ACTION_MEDIA_SET_VOLUME,
            Self::SelectTrack { .. } => ACTION_MEDIA_SELECT_TRACK,
        }
    }

    pub fn to_action_params(&self) -> Value {
        match self {
            Self::Play | Self::Pause => json!({}),
            Self::Seek { position_ms } => json!({ "position_ms": position_ms }),
            Self::SetVolume { volume, muted } => match muted {
                Some(flag) => json!({ "volume": volume, "muted": flag }),
                None => json!({ "volume": volume }),
            },
            Self::SelectTrack { track_id } => json!({ "track_id": track_id }),
        }
    }
}

fn expect_object<'a>(
    action: &str,
    params: &'a Value,
) -> Result<&'a serde_json::Map<String, Value>, MediaProviderError> {
    params
        .as_object()
        .ok_or_else(|| MediaProviderError::InvalidCommand {
            reason: format!("{action} params must be a JSON object"),
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaProviderError {
    SessionNotFound {
        key: SemanticKey,
    },
    UnsupportedAction {
        action: String,
    },
    InvalidCommand {
        reason: String,
    },
    InvalidFrame {
        width: u32,
        height: u32,
        actual_len: usize,
    },
    DecodeFailed {
        reason: String,
    },
    UnsupportedMedia {
        reason: String,
    },
}

impl fmt::Display for MediaProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SessionNotFound { key } => write!(f, "media session not found for key `{key}`"),
            Self::UnsupportedAction { action } => {
                write!(f, "unsupported media action `{action}`")
            }
            Self::InvalidCommand { reason } => write!(f, "invalid media command: {reason}"),
            Self::InvalidFrame {
                width,
                height,
                actual_len,
            } => write!(
                f,
                "invalid RGBA8 media frame ({width}x{height}, actual bytes={actual_len})"
            ),
            Self::DecodeFailed { reason } => write!(f, "media decode failed: {reason}"),
            Self::UnsupportedMedia { reason } => write!(f, "unsupported media: {reason}"),
        }
    }
}

impl std::error::Error for MediaProviderError {}

/// Object-safe, Sans-I/O media decoding and playback provider contract.
pub trait MediaProvider: Send {
    fn name(&self) -> &'static str;

    fn capabilities(&self) -> MediaCapabilityMatrix;

    /// Opens or resets the media session for `key`, returning the initialized metadata.
    fn open(
        &mut self,
        key: &SemanticKey,
        initial: MediaMetadata,
    ) -> Result<MediaMetadata, MediaProviderError>;

    fn apply_command(
        &mut self,
        key: &SemanticKey,
        cmd: MediaCommand,
    ) -> Result<MediaMetadata, MediaProviderError>;

    /// Advances playback time for `key` by `delta_ms` using an explicit logical clock delta.
    fn advance(
        &mut self,
        key: &SemanticKey,
        delta_ms: u64,
    ) -> Result<MediaMetadata, MediaProviderError>;

    fn metadata(&self, key: &SemanticKey) -> Option<&MediaMetadata>;

    fn active_cue(&self, key: &SemanticKey) -> Option<(&MediaTrackData, &WebVttCue)>;

    /// Polls the latest changed RGBA8 video frame, returning `Ok(None)` if the frame is unchanged.
    fn poll_video_frame(
        &mut self,
        key: &SemanticKey,
    ) -> Result<Option<MediaFrame>, MediaProviderError>;

    fn close(&mut self, key: &SemanticKey);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::{MediaRenderMode, VectorGraphicData, VectorPrimitive};
    use crate::style::Color;

    #[test]
    fn media_frame_validates_dimensions_and_buffer_length() {
        let ok = MediaFrame::new(2, 3, 120, vec![255; 2 * 3 * 4]).expect("valid frame");
        assert_eq!(ok.pts_ms, 120);

        assert!(matches!(
            MediaFrame::new(0, 3, 0, vec![]),
            Err(MediaProviderError::InvalidFrame { width: 0, .. })
        ));
        assert!(matches!(
            MediaFrame::new(2, 0, 0, vec![]),
            Err(MediaProviderError::InvalidFrame { height: 0, .. })
        ));
        assert!(matches!(
            MediaFrame::new(2, 2, 0, vec![0; 15]),
            Err(MediaProviderError::InvalidFrame {
                width: 2,
                height: 2,
                actual_len: 15
            })
        ));
    }

    #[test]
    fn media_command_parses_all_standard_actions_and_rejects_invalid_params() {
        assert_eq!(
            MediaCommand::from_action(ACTION_MEDIA_PLAY, &json!({})).unwrap(),
            MediaCommand::Play
        );
        assert_eq!(
            MediaCommand::from_action(ACTION_MEDIA_PAUSE, &json!({})).unwrap(),
            MediaCommand::Pause
        );
        assert_eq!(
            MediaCommand::from_action(ACTION_MEDIA_SEEK, &json!({ "position_ms": 4200 })).unwrap(),
            MediaCommand::Seek { position_ms: 4200 }
        );
        assert_eq!(
            MediaCommand::from_action(
                ACTION_MEDIA_SET_VOLUME,
                &json!({ "volume": 0.75, "muted": true })
            )
            .unwrap(),
            MediaCommand::SetVolume {
                volume: 0.75,
                muted: Some(true)
            }
        );
        assert_eq!(
            MediaCommand::from_action(ACTION_MEDIA_SET_VOLUME, &json!({ "volume": 0.5 })).unwrap(),
            MediaCommand::SetVolume {
                volume: 0.5,
                muted: None
            }
        );
        assert_eq!(
            MediaCommand::from_action(ACTION_MEDIA_SELECT_TRACK, &json!({ "track_id": "zh" }))
                .unwrap(),
            MediaCommand::SelectTrack {
                track_id: Some("zh".into())
            }
        );
        assert_eq!(
            MediaCommand::from_action(ACTION_MEDIA_SELECT_TRACK, &json!({ "track_id": null }))
                .unwrap(),
            MediaCommand::SelectTrack { track_id: None }
        );

        assert!(matches!(
            MediaCommand::from_action("media.unknown", &json!({})),
            Err(MediaProviderError::UnsupportedAction { .. })
        ));
        assert!(matches!(
            MediaCommand::from_action(ACTION_MEDIA_SEEK, &json!({ "position_ms": -5 })),
            Err(MediaProviderError::InvalidCommand { .. })
        ));
        assert!(matches!(
            MediaCommand::from_action(
                ACTION_MEDIA_SET_VOLUME,
                &json!({ "volume": 0.5, "muted": "yes" })
            ),
            Err(MediaProviderError::InvalidCommand { .. })
        ));
        assert!(matches!(
            MediaCommand::from_action(ACTION_MEDIA_SELECT_TRACK, &json!({})),
            Err(MediaProviderError::InvalidCommand { .. })
        ));
        assert!(matches!(
            MediaCommand::from_action(ACTION_MEDIA_PLAY, &json!(123)),
            Err(MediaProviderError::InvalidCommand { .. })
        ));
    }

    #[test]
    fn vector_primitive_keeps_stage1_json_compatibility_and_supports_optional_styles() {
        let stage1_json = json!({
            "title": "Legacy Chart",
            "view_box": [0.0, 0.0, 100.0, 50.0],
            "primitives": [
                { "shape": "rect", "x": 1.0, "y": 2.0, "width": 10.0, "height": 20.0, "label": "bar" },
                { "shape": "circle", "cx": 5.0, "cy": 5.0, "r": 3.0 },
                { "shape": "line", "x1": 0.0, "y1": 0.0, "x2": 10.0, "y2": 10.0 },
                { "shape": "path", "d": "M 0 0 L 10 10 Z" },
                { "shape": "text", "x": 2.0, "y": 12.0, "content": "OK" }
            ]
        });
        let legacy: VectorGraphicData =
            serde_json::from_value(stage1_json).expect("Stage 1 JSON deserializes cleanly");
        assert_eq!(legacy.primitives.len(), 5);

        let styled = VectorGraphicData {
            title: "Styled".into(),
            description: Some("With color".into()),
            view_box: [0.0, 0.0, 40.0, 40.0],
            primitives: vec![VectorPrimitive::Rect {
                x: 2.0,
                y: 2.0,
                width: 10.0,
                height: 10.0,
                rx: None,
                ry: None,
                fill: Some(Color::rgb(255, 0, 128).into()),
                stroke: Some(Color::white().into()),
                stroke_width: Some(1.5),
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("box".into()),
            }],
        };
        let encoded = serde_json::to_string(&styled).expect("serialize styled");
        let decoded: VectorGraphicData = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded, styled);

        let matrix = MediaCapabilityMatrix::gpu_with_media_provider();
        assert_eq!(matrix.video, MediaRenderMode::GpuTexture);
        assert_eq!(matrix.vector_graphic, MediaRenderMode::GpuTexture);
    }
}
