#![allow(dead_code)]

use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor};
use ironside_core::geometry::Size;
use ironside_core::semantic::{
    ACTION_MEDIA_PLAY, ActionBinding, CanvasData, CustomNodeData, LiveRegionPoliteness,
    MediaMetadata, MediaPlaybackState, MediaTrackData, MediaTrackKind, NativeIslandData,
    SemanticKey, SemanticNodeDraft, SemanticPayload, SemanticRole, SemanticState, SemanticTree,
    SemanticTreeBuilder, SemanticTreeError, VectorGraphicData, VectorPrimitive, WebVttCue,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelHandle};
use ironside_protocol::schema::{CoreSchemaName, export_core_schema, validate_instance};
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{DesktopApp, KernelSurface, SemanticRenderMetrics};
use serde_json::{Value, json};

pub fn sk(s: &str) -> SemanticKey {
    SemanticKey::new(s).expect("valid static semantic key")
}

pub fn draft(key: &str, role: SemanticRole) -> SemanticNodeDraft {
    SemanticNodeDraft::new(sk(key), role)
}

pub fn assert_schema(name: CoreSchemaName, value: &Value) {
    validate_instance(&export_core_schema(name), value)
        .unwrap_or_else(|err| panic!("schema {name:?} validation failed: {err}"));
}

pub fn spawn_todo_kernel() -> KernelHandle {
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    KernelHandle::spawn(kernel)
}

pub fn mount_todo_desktop(handle: &KernelHandle) -> (DesktopApp, ironside_ui::KernelSurfaceSync) {
    let (surface, sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("local-user").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        todo_view_overrides(),
    );
    let app = DesktopApp::with_kernel_sync(surface, sync.clone(), Size::new(820.0, 600.0), 1.0);
    (app, sync)
}

pub struct RichStudioApp {
    pub badge: String,
    pub purged: bool,
}

impl KernelApp for RichStudioApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("test.studio", "Media Studio", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        let obj = || json!({ "type": "object" });
        vec![
            ActionDescriptor::new(
                "studio.set_badge",
                "Badge",
                "Update",
                ActionRisk::Write,
                obj(),
            ),
            ActionDescriptor::new(
                "studio.purge",
                "Purge",
                "Purge",
                ActionRisk::Destructive,
                obj(),
            ),
        ]
    }

    fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {
        match req.action.as_str() {
            "studio.set_badge" => {
                self.badge = req.params["badge"].as_str().unwrap_or("REC").into();
                Ok(json!({ "badge": self.badge }))
            }
            "studio.purge" => {
                self.purged = true;
                Ok(json!({ "purged": true }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root =
            b.set_root(draft("studio", SemanticRole::Document).with_label("Media Studio"))?;
        let hdr = b.add_child(root, draft("studio/header", SemanticRole::Header))?;
        let h1 = SemanticState {
            heading_level: Some(1),
            ..SemanticState::default()
        };
        b.add_child(
            hdr,
            draft("studio/header/title", SemanticRole::Heading)
                .with_label("Keynote")
                .with_state(h1),
        )?;
        b.add_child(
            hdr,
            draft("studio/header/badge", SemanticRole::Badge).with_value(&self.badge),
        )?;

        let tbl = b.add_child(
            root,
            draft("studio/chapters", SemanticRole::Table).with_label("Chapters"),
        )?;
        let row = b.add_child(tbl, draft("studio/chapters/row:1", SemanticRole::Row))?;
        b.add_child(
            row,
            draft("studio/chapters/row:1/cell", SemanticRole::Cell).with_value("Arch"),
        )?;

        let play_act = ActionBinding::new(ACTION_MEDIA_PLAY).with_trigger("press");
        b.add_child(
            root,
            draft("studio/play", SemanticRole::Button)
                .with_label("Play")
                .with_action(play_act),
        )?;
        let live = SemanticState {
            live_region: LiveRegionPoliteness::Assertive,
            ..SemanticState::default()
        };
        b.add_child(
            root,
            draft("studio/alert", SemanticRole::Alert)
                .with_value("Online")
                .with_state(live),
        )?;

        let track = MediaTrackData {
            id: "zh".into(),
            kind: MediaTrackKind::Subtitles,
            lang: "zh-CN".into(),
            label: "中文字幕".into(),
            active: true,
            cues: vec![WebVttCue {
                start_ms: 1000,
                end_ms: 4500,
                text: "欢迎体验 Ironside 无障碍桥接".into(),
            }],
        };
        let media = MediaMetadata {
            src: "file://keynote.mp4".into(),
            playback_state: MediaPlaybackState::Playing,
            current_time_ms: 2000,
            duration_ms: Some(120_000),
            muted: false,
            volume: 0.8,
            tracks: vec![track.clone()],
        };
        let vid = b.add_child(
            root,
            draft("studio/player", SemanticRole::Video)
                .with_label("Keynote Player")
                .with_payload(SemanticPayload::Media(media)),
        )?;
        b.add_child(
            vid,
            draft("studio/player/track:zh", SemanticRole::MediaTrack)
                .with_label("中文字幕")
                .with_payload(SemanticPayload::MediaTrack(track)),
        )?;

        let vg = VectorGraphicData {
            title: "Latency Chart".into(),
            description: Some("P99 latency under 2ms".into()),
            view_box: [0.0, 0.0, 200.0, 100.0],
            primitives: vec![
                VectorPrimitive::Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 40.0,
                    height: 60.0,
                    rx: None,
                    ry: None,
                    fill: None,
                    stroke: None,
                    stroke_width: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("GPU".into()),
                },
                VectorPrimitive::Text {
                    x: 12.0,
                    y: 12.0,
                    content: "1.2ms".into(),
                    fill: None,
                    font_size: None,
                },
            ],
        };
        b.add_child(
            root,
            draft("studio/chart", SemanticRole::VectorGraphic)
                .with_payload(SemanticPayload::VectorGraphic(vg)),
        )?;
        b.add_child(
            root,
            draft("studio/waveform", SemanticRole::Canvas).with_payload(SemanticPayload::Canvas(
                CanvasData {
                    width: 240.0,
                    height: 60.0,
                    fallback_description: "Audio waveform -12dB".into(),
                },
            )),
        )?;
        b.add_child(
            root,
            draft("studio/native", SemanticRole::NativeIsland).with_payload(
                SemanticPayload::NativeIsland(NativeIslandData {
                    host_kind: "appkit.avplayer".into(),
                    provider_plugin_id: None,
                    title: Some("Native Preview".into()),
                    interactive: true,
                }),
            ),
        )?;
        b.add_child(
            root,
            draft("studio/custom", SemanticRole::Custom).with_payload(SemanticPayload::Custom(
                CustomNodeData {
                    kind: "studio.timeline".into(),
                    schema_uri: None,
                    schema: None,
                    payload: json!({ "fps": 60 }),
                },
            )),
        )?;
        b.build()
    }
}
