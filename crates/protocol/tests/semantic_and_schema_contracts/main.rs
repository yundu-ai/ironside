mod core_schemas;
mod hardware_schemas;

use ironside_core::semantic::{
    ACTION_MEDIA_PLAY, ActionBinding, CanvasData, CustomNodeData, LiveRegionPoliteness,
    MediaMetadata, MediaPlaybackState, MediaTrackData, MediaTrackKind, NativeIslandData,
    SemanticKey, SemanticNodeDraft, SemanticPayload, SemanticRole, SemanticState, SemanticTree,
    SemanticTreeBuilder, VectorGraphicData, VectorPrimitive, WebVttCue,
};
use serde_json::json;

pub fn build_all_families_tree() -> SemanticTree {
    let mut b = SemanticTreeBuilder::new();
    let root = b
        .set_root(
            SemanticNodeDraft::new(
                SemanticKey::new("media.studio").unwrap(),
                SemanticRole::Document,
            )
            .with_label("Media Studio"),
        )
        .unwrap();

    let header = b
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("media.studio/header").unwrap(),
                SemanticRole::Header,
            ),
        )
        .unwrap();
    let h1_state = SemanticState {
        heading_level: Some(1),
        ..SemanticState::default()
    };
    b.add_child(
        header,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/header/title").unwrap(),
            SemanticRole::Heading,
        )
        .with_label("Release Keynote")
        .with_state(h1_state),
    )
    .unwrap();
    b.add_child(
        header,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/header/badge").unwrap(),
            SemanticRole::Badge,
        )
        .with_value("LIVE"),
    )
    .unwrap();

    let table = b
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("media.studio/chapters").unwrap(),
                SemanticRole::Table,
            )
            .with_label("Chapter Table"),
        )
        .unwrap();
    let row = b
        .add_child(
            table,
            SemanticNodeDraft::new(
                SemanticKey::new("media.studio/chapters/row:1").unwrap(),
                SemanticRole::Row,
            ),
        )
        .unwrap();
    b.add_child(
        row,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/chapters/row:1/title").unwrap(),
            SemanticRole::Cell,
        )
        .with_value("Architecture Overview"),
    )
    .unwrap();

    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/controls/play").unwrap(),
            SemanticRole::Button,
        )
        .with_label("Play")
        .with_action(ActionBinding::new(ACTION_MEDIA_PLAY).with_trigger("press")),
    )
    .unwrap();

    let alert_state = SemanticState {
        live_region: LiveRegionPoliteness::Assertive,
        ..SemanticState::default()
    };
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/status/alert").unwrap(),
            SemanticRole::Alert,
        )
        .with_value("Stream connected")
        .with_state(alert_state),
    )
    .unwrap();

    let track = MediaTrackData {
        id: "zh-sub".into(),
        kind: MediaTrackKind::Subtitles,
        lang: "zh-CN".into(),
        label: "中文字幕".into(),
        active: true,
        cues: vec![WebVttCue {
            start_ms: 1000,
            end_ms: 4500,
            text: "欢迎体验 Ironside Agent Kernel".into(),
        }],
    };
    let video = b
        .add_child(
            root,
            SemanticNodeDraft::new(
                SemanticKey::new("media.studio/player").unwrap(),
                SemanticRole::Video,
            )
            .with_label("Keynote Player")
            .with_payload(SemanticPayload::Media(MediaMetadata {
                src: "file://keynote.mp4".into(),
                playback_state: MediaPlaybackState::Playing,
                current_time_ms: 2000,
                duration_ms: Some(120_000),
                muted: false,
                volume: 0.8,
                tracks: vec![track.clone()],
            })),
        )
        .unwrap();
    b.add_child(
        video,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/player/track:zh").unwrap(),
            SemanticRole::MediaTrack,
        )
        .with_label("中文字幕")
        .with_payload(SemanticPayload::MediaTrack(track)),
    )
    .unwrap();

    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/chart").unwrap(),
            SemanticRole::VectorGraphic,
        )
        .with_payload(SemanticPayload::VectorGraphic(VectorGraphicData {
            title: "Latency Chart".into(),
            description: Some("P99 latency under 2ms".into()),
            view_box: [0.0, 0.0, 200.0, 100.0],
            primitives: vec![
                VectorPrimitive::Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 40.0,
                    height: 70.0,
                    rx: None,
                    ry: None,
                    fill: None,
                    stroke: None,
                    stroke_width: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("Terminal".into()),
                },
                VectorPrimitive::Text {
                    x: 10.0,
                    y: 12.0,
                    content: "1.2ms".into(),
                    fill: None,
                    font_size: None,
                },
            ],
        })),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/waveform").unwrap(),
            SemanticRole::Canvas,
        )
        .with_payload(SemanticPayload::Canvas(CanvasData {
            width: 300.0,
            height: 60.0,
            fallback_description: "Audio waveform level -12dB".into(),
        })),
    )
    .unwrap();

    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/native_preview").unwrap(),
            SemanticRole::NativeIsland,
        )
        .with_payload(SemanticPayload::NativeIsland(NativeIslandData {
            host_kind: "appkit.avplayer".into(),
            provider_plugin_id: Some("org.example.video-plugin".into()),
            title: Some("Native Video Layer".into()),
            interactive: true,
        })),
    )
    .unwrap();
    b.add_child(
        root,
        SemanticNodeDraft::new(
            SemanticKey::new("media.studio/timeline").unwrap(),
            SemanticRole::Custom,
        )
        .with_payload(SemanticPayload::Custom(CustomNodeData {
            kind: "studio.timeline".into(),
            schema_uri: Some("urn:ironside:schema:studio.timeline:v1".into()),
            schema: Some(json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {
                    "fps": { "type": "integer", "minimum": 1 },
                    "zoom": { "type": "number", "exclusiveMinimum": 0 }
                },
                "required": ["fps", "zoom"],
                "additionalProperties": false
            })),
            payload: json!({ "fps": 60, "zoom": 1.5 }),
        })),
    )
    .unwrap();

    b.build().expect("all 8 families tree builds cleanly")
}
