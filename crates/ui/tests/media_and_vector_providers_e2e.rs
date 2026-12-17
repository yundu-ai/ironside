//! Dual-Seam offline E2E verification for Phase 2C:
//! - Seam 1: Offscreen `GpuRenderer::render_to_rgba` verifying SVG-parsed `VectorGraphic` colors &
//!   `view_box` clipping, plus `ACTION_MEDIA_PLAY` / `advance` / `ACTION_MEDIA_SEEK` updating GPU
//!   video texture pixels deterministically via `SyntheticMediaProvider`.
//! - Seam 2: Headless `TerminalRenderer` + `CellBuffer` attached to the exact same `AgentKernel`
//!   instance verifying deterministic `FallbackSummary` output (vector title/description, video
//!   playback state/timestamp, and active WebVTT cue switching across `SEEK` & `SELECT_TRACK`).

use std::sync::{Arc, Mutex};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, CapabilityPolicy,
    DispatchOutcome,
};
use ironside_core::geometry::Size;
use ironside_core::render::Renderer;
use ironside_core::semantic::{
    ACTION_MEDIA_PAUSE, ACTION_MEDIA_PLAY, ACTION_MEDIA_SEEK, ACTION_MEDIA_SELECT_TRACK,
    ACTION_MEDIA_SET_VOLUME, ActionBinding, MediaCapabilityMatrix, MediaCommand, MediaMetadata,
    MediaPlaybackState, MediaProvider, MediaTrackData, MediaTrackKind, SemanticKey,
    SemanticNodeDraft, SemanticPayload, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError, VectorGraphicData, WebVttCue,
};
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::media::{MediaTextureRegistry, SyntheticMediaProvider};
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_render_gpu::svg::svg_to_vector_graphic;
use ironside_render_gpu::{CosmicTextMeasurer, GpuRenderer};
use ironside_render_terminal::{TerminalRenderer, TerminalTextMeasurer};
use ironside_widget::semantic_surface::{
    KernelSurface, SemanticRenderMetrics, ViewOverrideRegistry,
};
use serde_json::{Value, json};

const DEMO_SVG: &str = r##"
<svg viewBox="0 0 120 80">
  <title>Signal Meter</title>
  <desc>Vector telemetry indicator</desc>
  <rect x="0" y="0" width="120" height="80" fill="#102030" />
  <rect x="10" y="10" width="40" height="40" fill="#ff2020" />
  <circle cx="90" cy="40" r="18" fill="#20dd40" />
  <rect x="130" y="0" width="40" height="80" fill="#ffff00" />
</svg>
"##;

const ACTION_MEDIA_TICK: &str = "media.tick";

struct RichMediaKernelApp {
    vector_key: SemanticKey,
    video_key: SemanticKey,
    vector_data: VectorGraphicData,
    provider: Arc<Mutex<SyntheticMediaProvider>>,
}

impl RichMediaKernelApp {
    fn new(provider: Arc<Mutex<SyntheticMediaProvider>>) -> Self {
        let parsed = svg_to_vector_graphic(DEMO_SVG).expect("parse demo svg");
        let vector_key = SemanticKey::new("media/chart").unwrap();
        let video_key = SemanticKey::new("media/player").unwrap();

        let initial_media = MediaMetadata {
            src: "synthetic://demo-stream".into(),
            playback_state: MediaPlaybackState::Idle,
            current_time_ms: 0,
            duration_ms: Some(10_000),
            muted: false,
            volume: 0.8,
            tracks: vec![
                MediaTrackData {
                    id: "en".into(),
                    kind: MediaTrackKind::Subtitles,
                    lang: "en".into(),
                    label: "English".into(),
                    active: true,
                    cues: vec![
                        WebVttCue {
                            start_ms: 0,
                            end_ms: 2_999,
                            text: "Opening cue EN".into(),
                        },
                        WebVttCue {
                            start_ms: 3_000,
                            end_ms: 10_000,
                            text: "Midpoint cue EN".into(),
                        },
                    ],
                },
                MediaTrackData {
                    id: "zh".into(),
                    kind: MediaTrackKind::Subtitles,
                    lang: "zh-CN".into(),
                    label: "Chinese".into(),
                    active: false,
                    cues: vec![
                        WebVttCue {
                            start_ms: 0,
                            end_ms: 2_999,
                            text: "Opening cue ZH".into(),
                        },
                        WebVttCue {
                            start_ms: 3_000,
                            end_ms: 10_000,
                            text: "Midpoint cue ZH".into(),
                        },
                    ],
                },
            ],
        };
        provider
            .lock()
            .unwrap()
            .open(&video_key, initial_media)
            .expect("open synthetic session");

        Self {
            vector_key,
            video_key,
            vector_data: parsed.graphic,
            provider,
        }
    }
}

impl KernelApp for RichMediaKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("demo.rich_media", "Rich Media E2E App", "0.4.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        let obj_schema = json!({ "type": "object", "additionalProperties": false });
        vec![
            ActionDescriptor::new(
                ACTION_MEDIA_PLAY,
                "Play",
                "Start or resume playback",
                ActionRisk::Write,
                obj_schema.clone(),
            ),
            ActionDescriptor::new(
                ACTION_MEDIA_PAUSE,
                "Pause",
                "Pause playback",
                ActionRisk::Write,
                obj_schema,
            ),
            ActionDescriptor::new(
                ACTION_MEDIA_SEEK,
                "Seek",
                "Seek playback position",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "required": ["position_ms"],
                    "properties": { "position_ms": { "type": "integer", "minimum": 0 } },
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                ACTION_MEDIA_SET_VOLUME,
                "Set Volume",
                "Adjust volume or mute",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "required": ["volume"],
                    "properties": {
                        "volume": { "type": "number" },
                        "muted": { "type": "boolean" }
                    },
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                ACTION_MEDIA_SELECT_TRACK,
                "Select Track",
                "Switch active WebVTT track",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "track_id": { "type": ["string", "null"] } },
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                ACTION_MEDIA_TICK,
                "Tick",
                "Advance synthetic media clock",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "required": ["delta_ms"],
                    "properties": { "delta_ms": { "type": "integer", "minimum": 0 } },
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let provider = self.provider.lock().unwrap();
        let meta = provider
            .metadata(&self.video_key)
            .expect("session metadata")
            .clone();

        let mut builder = SemanticTreeBuilder::new();
        let root_id = builder.set_root(
            SemanticNodeDraft::new(
                SemanticKey::new("media/root").unwrap(),
                SemanticRole::Document,
            )
            .with_label("Rich Media Showcase"),
        )?;
        builder.add_child(
            root_id,
            SemanticNodeDraft::new(self.vector_key.clone(), SemanticRole::VectorGraphic)
                .with_label(&self.vector_data.title)
                .with_payload(SemanticPayload::VectorGraphic(self.vector_data.clone())),
        )?;
        builder.add_child(
            root_id,
            SemanticNodeDraft::new(self.video_key.clone(), SemanticRole::Video)
                .with_label("Telemetry Feed")
                .with_description("Synthetic offline stream")
                .with_action(ActionBinding::new(ACTION_MEDIA_PLAY))
                .with_payload(SemanticPayload::Media(meta)),
        )?;
        builder.build()
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        let mut provider = self.provider.lock().unwrap();
        if request.action == ACTION_MEDIA_TICK {
            let delta = request
                .params
                .get("delta_ms")
                .and_then(Value::as_u64)
                .ok_or_else(|| ActionError::InvalidParams {
                    reason: "delta_ms required".into(),
                })?;
            let meta = provider.advance(&self.video_key, delta).map_err(|e| {
                ActionError::ExecutionFailed {
                    reason: e.to_string(),
                }
            })?;
            return Ok(json!({ "current_time_ms": meta.current_time_ms }));
        }

        let cmd = MediaCommand::from_action(&request.action, &request.params).map_err(|err| {
            ActionError::InvalidParams {
                reason: err.to_string(),
            }
        })?;
        let meta = provider
            .apply_command(&self.video_key, cmd)
            .map_err(|err| ActionError::ExecutionFailed {
                reason: err.to_string(),
            })?;
        Ok(json!({
            "playback_state": meta.playback_state,
            "current_time_ms": meta.current_time_ms,
        }))
    }
}

fn sync_video_frame_to_gpu(
    provider: &Arc<Mutex<SyntheticMediaProvider>>,
    textures: &MediaTextureRegistry,
    video_key: &SemanticKey,
    gpu: &mut GpuRenderer,
) -> bool {
    let frame = provider
        .lock()
        .unwrap()
        .poll_video_frame(video_key)
        .expect("poll frame");
    if let Some(frame) = frame {
        let image_id = textures.get_or_allocate(video_key);
        gpu.upload_rgba_texture(image_id, frame.width, frame.height, &frame.rgba)
            .expect("upload rgba texture");
        true
    } else {
        false
    }
}

fn render_gpu_surface(
    rt: &mut Runtime,
    layout: &mut LayoutTree,
    measurer: &CosmicTextMeasurer,
    gpu: &mut GpuRenderer,
    viewport: Size<f32>,
) -> Vec<u8> {
    rt.update();
    let tree = rt.widget_tree().expect("mounted tree");
    layout.sync_widget_tree(tree);
    layout.compute(viewport, measurer);
    let scene = SceneBuilder::build(tree, layout);
    gpu.render_to_rgba(&scene, viewport, 1.0)
        .expect("offscreen render")
        .pixels
}

fn render_terminal_surface(
    rt: &mut Runtime,
    layout: &mut LayoutTree,
    cols: usize,
    rows: usize,
) -> String {
    rt.update();
    let tree = rt.widget_tree().expect("mounted tree");
    let measurer = TerminalTextMeasurer;
    let viewport = Size::new(cols as f32, rows as f32);
    layout.sync_widget_tree(tree);
    layout.compute(viewport, &measurer);
    let scene = SceneBuilder::build(tree, layout);

    let mut renderer = TerminalRenderer::new(cols, rows);
    renderer.render(&scene);
    renderer.buffer().to_plain_text()
}

fn dispatch_ok(handle: &KernelHandle, actor: &Actor, action: &str, params: Value) {
    let outcome = handle
        .dispatch(ActionRequest::new(actor.clone(), action, params))
        .wait()
        .expect("dispatch ok");
    assert!(matches!(outcome, DispatchOutcome::Applied(_)));
}

#[test]
fn shared_kernel_renders_vector_and_video_on_gpu_and_falls_back_on_terminal() {
    let provider = Arc::new(Mutex::new(SyntheticMediaProvider::new()));
    let video_key = SemanticKey::new("media/player").unwrap();
    let app = RichMediaKernelApp::new(Arc::clone(&provider));
    let kernel = AgentKernel::mount_with_config(
        app,
        KernelConfig {
            policy: CapabilityPolicy::human_and_system_default(),
            ..KernelConfig::default()
        },
    )
    .expect("mount rich media app");
    let handle = KernelHandle::spawn(kernel);
    let actor = Actor::human("reviewer");

    let textures = MediaTextureRegistry::new();
    let _video_image_id = textures.get_or_allocate(&video_key);
    let mut gpu = GpuRenderer::new_headless().expect("headless wgpu adapter");
    assert!(sync_video_frame_to_gpu(
        &provider, &textures, &video_key, &mut gpu
    ));

    let (gpu_surface, gpu_sync) = KernelSurface::attach_with_media(
        handle.clone(),
        actor.clone(),
        SemanticRenderMetrics::desktop(),
        MediaCapabilityMatrix::gpu_with_media_provider(),
        Some(textures.clone()),
        ViewOverrideRegistry::new(),
    );
    let mut gpu_rt = Runtime::new();
    gpu_rt.mount(gpu_surface);
    let mut gpu_layout = LayoutTree::new();
    let gpu_measurer = CosmicTextMeasurer::new();
    let gpu_viewport = Size::new(420.0, 360.0);

    let (term_surface, term_sync) = KernelSurface::attach_with_media(
        handle.clone(),
        actor.clone(),
        SemanticRenderMetrics::terminal(),
        MediaCapabilityMatrix::headless_or_terminal(),
        None,
        ViewOverrideRegistry::new(),
    );
    let mut term_rt = Runtime::new();
    term_rt.mount(term_surface);
    let mut term_layout = LayoutTree::new();

    let pixels_idle = render_gpu_surface(
        &mut gpu_rt,
        &mut gpu_layout,
        &gpu_measurer,
        &mut gpu,
        gpu_viewport,
    );
    let has_red = pixels_idle
        .chunks_exact(4)
        .any(|p| p[0] > 200 && p[1] < 60 && p[2] < 60 && p[3] > 200);
    let has_green = pixels_idle
        .chunks_exact(4)
        .any(|p| p[0] < 80 && p[1] > 180 && p[2] < 100 && p[3] > 200);
    let has_clipped_yellow = pixels_idle
        .chunks_exact(4)
        .any(|p| p[0] > 240 && p[1] > 240 && p[2] < 20 && p[3] > 200);
    assert!(
        has_red,
        "expected red rect from SVG VectorGraphic on GPU canvas"
    );
    assert!(
        has_green,
        "expected green circle from SVG VectorGraphic on GPU canvas"
    );
    assert!(
        !has_clipped_yellow,
        "out-of-viewBox yellow rect must be clipped cleanly"
    );

    let term_idle = render_terminal_surface(&mut term_rt, &mut term_layout, 120, 20);
    assert!(term_idle.contains("Signal Meter"), "term: {term_idle}");
    assert!(
        term_idle.contains("Vector telemetry indicator"),
        "term: {term_idle}"
    );
    assert!(term_idle.contains("Telemetry Feed"), "term: {term_idle}");
    assert!(term_idle.contains("video:idle"), "term: {term_idle}");
    assert!(term_idle.contains("Opening cue EN"), "term: {term_idle}");

    dispatch_ok(&handle, &actor, ACTION_MEDIA_PLAY, json!({}));
    dispatch_ok(
        &handle,
        &actor,
        ACTION_MEDIA_TICK,
        json!({ "delta_ms": 4000 }),
    );
    assert!(sync_video_frame_to_gpu(
        &provider, &textures, &video_key, &mut gpu
    ));
    gpu_sync.sync_now();
    term_sync.sync_now();

    let pixels_playing = render_gpu_surface(
        &mut gpu_rt,
        &mut gpu_layout,
        &gpu_measurer,
        &mut gpu,
        gpu_viewport,
    );
    assert_ne!(
        pixels_idle, pixels_playing,
        "GPU video texture pixels must change deterministically after PLAY + advance"
    );

    let term_playing = render_terminal_surface(&mut term_rt, &mut term_layout, 120, 20);
    assert!(
        term_playing.contains("video:playing 4000ms/10000ms"),
        "term: {term_playing}"
    );
    assert!(
        term_playing.contains("Midpoint cue EN"),
        "term: {term_playing}"
    );

    dispatch_ok(
        &handle,
        &actor,
        ACTION_MEDIA_SELECT_TRACK,
        json!({ "track_id": "zh" }),
    );
    dispatch_ok(
        &handle,
        &actor,
        ACTION_MEDIA_SEEK,
        json!({ "position_ms": 1000 }),
    );
    assert!(sync_video_frame_to_gpu(
        &provider, &textures, &video_key, &mut gpu
    ));
    gpu_sync.sync_now();
    term_sync.sync_now();

    let pixels_seeked = render_gpu_surface(
        &mut gpu_rt,
        &mut gpu_layout,
        &gpu_measurer,
        &mut gpu,
        gpu_viewport,
    );
    assert_ne!(
        pixels_playing, pixels_seeked,
        "GPU video texture pixels must update after SEEK"
    );

    let term_zh = render_terminal_surface(&mut term_rt, &mut term_layout, 120, 20);
    assert!(term_zh.contains("1000ms/10000ms"), "term: {term_zh}");
    assert!(term_zh.contains("Opening cue ZH"), "term: {term_zh}");
}
