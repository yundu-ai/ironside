use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 标准媒体播放控制动作常量，供音视频节点绑定与外部 Agent 通用识别。
pub const ACTION_MEDIA_PLAY: &str = "media.play";
pub const ACTION_MEDIA_PAUSE: &str = "media.pause";
pub const ACTION_MEDIA_SEEK: &str = "media.seek";
pub const ACTION_MEDIA_SET_VOLUME: &str = "media.set_volume";
pub const ACTION_MEDIA_SELECT_TRACK: &str = "media.select_track";

/// 音视频播放状态机。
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

/// W3C WebVTT / HTML `<track>` 轨道类别。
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

/// 遵循 W3C WebVTT 语义的单条时间戳文本线索。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WebVttCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// `MediaTrack` 语义载荷（字幕、章节、音频描述等带时间戳轨道）。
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
    /// 查找给定播放时间戳命中的线索文本。
    pub fn active_cue_at(&self, time_ms: u64) -> Option<&WebVttCue> {
        self.cues
            .iter()
            .find(|cue| time_ms >= cue.start_ms && time_ms <= cue.end_ms)
    }
}

/// `Video` / `Audio` 媒体节点的播放状态与轨道语义载荷。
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
    /// 在无音视频解码 Provider（如无头或终端模式）下输出确定性播放状态与轨道摘要。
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

/// 结构化矢量图元（供 `VectorGraphic` 表达图标与图表语义）。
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
        label: Option<String>,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Path {
        d: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Text {
        x: f32,
        y: f32,
        content: String,
    },
}

/// `VectorGraphic` 节点的结构化矢量与语义元数据。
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

/// `Canvas` 节点的尺寸与语义回退描述。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CanvasData {
    pub width: f32,
    pub height: f32,
    pub fallback_description: String,
}

/// `NativeIsland` 宿主孤岛边界声明（覆盖操作系统原生控件与第三方插件外部视图）。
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

/// `Custom` 领域专有节点的 JSON Schema 声明与结构化载荷。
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

/// 节点按语义族附带的结构化载荷。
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

/// 媒体与图形渲染能力呈现模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MediaRenderMode {
    NativeHardware,
    GpuTexture,
    FallbackSummary,
}

/// 渲染后端声明的媒体与矢量能力矩阵，用于确定性能力协商与降级。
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
    /// 无头与终端环境的默认能力矩阵：全部确定性降级为结构化摘要与轨道文本。
    pub const fn headless_or_terminal() -> Self {
        Self {
            video: MediaRenderMode::FallbackSummary,
            audio: MediaRenderMode::FallbackSummary,
            vector_graphic: MediaRenderMode::FallbackSummary,
            canvas: MediaRenderMode::FallbackSummary,
        }
    }

    /// 基础 GPU 后端在未挂载音视频解码 Provider 时的默认能力矩阵。
    pub const fn gpu_without_media_provider() -> Self {
        Self {
            video: MediaRenderMode::FallbackSummary,
            audio: MediaRenderMode::FallbackSummary,
            vector_graphic: MediaRenderMode::GpuTexture,
            canvas: MediaRenderMode::GpuTexture,
        }
    }
}
