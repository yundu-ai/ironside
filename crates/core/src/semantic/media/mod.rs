pub mod provider;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::style::Color;

pub use provider::{MediaCommand, MediaFrame, MediaProvider, MediaProviderError};

pub const ACTION_MEDIA_PLAY: &str = "media.play";
pub const ACTION_MEDIA_PAUSE: &str = "media.pause";
pub const ACTION_MEDIA_SEEK: &str = "media.seek";
pub const ACTION_MEDIA_SET_VOLUME: &str = "media.set_volume";
pub const ACTION_MEDIA_SELECT_TRACK: &str = "media.select_track";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MediaPlaybackState {
    #[default]
    Idle,
    Playing,
    Paused,
    Buffering,
    Ended,
}

/// W3C WebVTT / HTML `<track>` kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MediaTrackKind {
    Subtitles,
    Captions,
    Descriptions,
    Chapters,
    Metadata,
}

/// Single W3C WebVTT timed text cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WebVttCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MediaTrackData {
    pub id: String,
    pub kind: MediaTrackKind,
    pub lang: String,
    pub label: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<WebVttCue>,
}

impl MediaTrackData {
    /// Returns the first cue whose `[start_ms, end_ms]` interval inclusively contains `time_ms`.
    pub fn active_cue_at(&self, time_ms: u64) -> Option<&WebVttCue> {
        self.cues
            .iter()
            .find(|cue| time_ms >= cue.start_ms && time_ms <= cue.end_ms)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MediaMetadata {
    pub src: String,
    #[serde(default)]
    pub playback_state: MediaPlaybackState,
    #[serde(default)]
    pub current_time_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<MediaTrackData>,
}

fn default_volume() -> f32 {
    1.0
}

impl MediaMetadata {
    /// Formats a deterministic playback and active-cue summary for headless or terminal surfaces.
    pub fn fallback_summary(&self, media_kind: &str) -> String {
        let state = match self.playback_state {
            MediaPlaybackState::Idle => "idle",
            MediaPlaybackState::Playing => "playing",
            MediaPlaybackState::Paused => "paused",
            MediaPlaybackState::Buffering => "buffering",
            MediaPlaybackState::Ended => "ended",
        };
        let duration = self
            .duration_ms
            .map(|d| format!("/{d}ms"))
            .unwrap_or_default();
        let active_cue = self
            .tracks
            .iter()
            .filter(|track| track.active)
            .find_map(|track| {
                track
                    .active_cue_at(self.current_time_ms)
                    .map(|cue| format!(" [{}: {}]", track.label, cue.text))
            })
            .unwrap_or_default();

        format!(
            "[{media_kind}:{state} {}ms{duration}]{active_cue}",
            self.current_time_ms
        )
    }
}

/// Keyword marker representing SVG `currentColor` inheritance in [`VectorColor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CurrentColorKeyword {
    CurrentColor,
}

/// Paint color on a [`VectorPrimitive`]: either a fixed RGBA color or inherited `currentColor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum VectorColor {
    Fixed(Color),
    Inherit(CurrentColorKeyword),
}

impl VectorColor {
    pub const fn fixed(color: Color) -> Self {
        Self::Fixed(color)
    }

    pub const fn current_color() -> Self {
        Self::Inherit(CurrentColorKeyword::CurrentColor)
    }

    pub const fn is_current_color(self) -> bool {
        matches!(self, Self::Inherit(CurrentColorKeyword::CurrentColor))
    }

    pub const fn resolve(self, current_color: Color) -> Color {
        match self {
            Self::Fixed(c) => c,
            Self::Inherit(CurrentColorKeyword::CurrentColor) => current_color,
        }
    }
}

impl From<Color> for VectorColor {
    fn from(color: Color) -> Self {
        Self::Fixed(color)
    }
}

/// SVG `stroke-linecap` style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StrokeLineCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// SVG `stroke-linejoin` style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StrokeLineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum VectorPrimitive {
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rx: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ry: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Polyline {
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Polygon {
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Path {
        d: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linecap: Option<StrokeLineCap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke_linejoin: Option<StrokeLineJoin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Text {
        x: f32,
        y: f32,
        content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<VectorColor>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font_size: Option<f32>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct VectorGraphicData {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub view_box: [f32; 4],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub primitives: Vec<VectorPrimitive>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CanvasData {
    pub width: f32,
    pub height: f32,
    pub fallback_description: String,
}

/// Host boundary metadata for an OS-native view or third-party plugin island.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NativeIslandData {
    pub host_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_plugin_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default = "default_true")]
    pub interactive: bool,
}

fn default_true() -> bool {
    true
}

/// Domain-specific custom node payload with optional inline or referenced JSON Schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CustomNodeData {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "payload_type", rename_all = "snake_case")]
pub enum SemanticPayload {
    Media(MediaMetadata),
    MediaTrack(MediaTrackData),
    VectorGraphic(VectorGraphicData),
    Canvas(CanvasData),
    NativeIsland(NativeIslandData),
    Custom(CustomNodeData),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MediaRenderMode {
    NativeHardware,
    GpuTexture,
    FallbackSummary,
}

/// Renderer capability matrix governing deterministic media and graphics degradation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MediaCapabilityMatrix {
    pub video: MediaRenderMode,
    pub audio: MediaRenderMode,
    pub vector_graphic: MediaRenderMode,
    pub canvas: MediaRenderMode,
}

impl MediaCapabilityMatrix {
    pub const fn headless_or_terminal() -> Self {
        Self {
            video: MediaRenderMode::FallbackSummary,
            audio: MediaRenderMode::FallbackSummary,
            vector_graphic: MediaRenderMode::FallbackSummary,
            canvas: MediaRenderMode::FallbackSummary,
        }
    }

    pub const fn gpu_without_media_provider() -> Self {
        Self {
            video: MediaRenderMode::FallbackSummary,
            audio: MediaRenderMode::FallbackSummary,
            vector_graphic: MediaRenderMode::GpuTexture,
            canvas: MediaRenderMode::GpuTexture,
        }
    }

    pub const fn gpu_with_media_provider() -> Self {
        Self {
            video: MediaRenderMode::GpuTexture,
            audio: MediaRenderMode::FallbackSummary,
            vector_graphic: MediaRenderMode::GpuTexture,
            canvas: MediaRenderMode::GpuTexture,
        }
    }
}
