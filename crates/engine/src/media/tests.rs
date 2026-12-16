use ironside_core::semantic::{
    ACTION_MEDIA_PAUSE, ACTION_MEDIA_PLAY, ACTION_MEDIA_SEEK, ACTION_MEDIA_SELECT_TRACK,
    ACTION_MEDIA_SET_VOLUME, MediaCommand, MediaMetadata, MediaPlaybackState, MediaProvider,
    MediaRenderMode, MediaTrackData, MediaTrackKind, SemanticKey, WebVttCue,
};
use serde_json::json;

use super::{
    MAX_EXTERNAL_MEDIA_IMAGE_ID, MediaBackendRegistry, MediaPlaybackMachine, MediaTextureRegistry,
    NoopMediaProvider, SyntheticMediaProvider,
};

fn sample_metadata() -> MediaMetadata {
    MediaMetadata {
        src: "ironside://demo/intro.mp4".into(),
        playback_state: MediaPlaybackState::Idle,
        current_time_ms: 0,
        duration_ms: Some(10_000),
        muted: false,
        volume: 0.8,
        tracks: vec![
            MediaTrackData {
                id: "zh".into(),
                kind: MediaTrackKind::Subtitles,
                lang: "zh-CN".into(),
                label: "中文字幕".into(),
                active: true,
                cues: vec![
                    WebVttCue {
                        start_ms: 0,
                        end_ms: 4_000,
                        text: "欢迎使用 Ironside".into(),
                    },
                    WebVttCue {
                        start_ms: 5_000,
                        end_ms: 9_000,
                        text: "跨端渲染同步完成".into(),
                    },
                ],
            },
            MediaTrackData {
                id: "en".into(),
                kind: MediaTrackKind::Subtitles,
                lang: "en-US".into(),
                label: "English".into(),
                active: false,
                cues: vec![
                    WebVttCue {
                        start_ms: 0,
                        end_ms: 4_000,
                        text: "Welcome to Ironside".into(),
                    },
                    WebVttCue {
                        start_ms: 5_000,
                        end_ms: 9_000,
                        text: "Cross-platform sync ready".into(),
                    },
                ],
            },
            MediaTrackData {
                id: "chapters".into(),
                kind: MediaTrackKind::Chapters,
                lang: "zh-CN".into(),
                label: "章节".into(),
                active: true,
                cues: vec![],
            },
        ],
    }
}

#[test]
fn playback_machine_transitions_clamping_ended_replay_and_webvtt_cues() {
    let mut machine = MediaPlaybackMachine::new(sample_metadata());

    machine.advance(2_000);
    assert_eq!(machine.metadata().current_time_ms, 0);
    assert_eq!(machine.metadata().playback_state, MediaPlaybackState::Idle);

    machine
        .apply_command(MediaCommand::from_action(ACTION_MEDIA_PLAY, &json!({})).unwrap())
        .unwrap();
    machine.advance(2_500);
    assert_eq!(machine.metadata().current_time_ms, 2_500);
    assert_eq!(
        machine
            .active_cue()
            .map(|(t, c)| (t.id.as_str(), c.text.as_str())),
        Some(("zh", "欢迎使用 Ironside"))
    );
    assert!(
        machine
            .fallback_summary("video")
            .contains("[video:playing 2500ms/10000ms] [中文字幕: 欢迎使用 Ironside]")
    );

    machine
        .apply_command(MediaCommand::from_action(ACTION_MEDIA_PAUSE, &json!({})).unwrap())
        .unwrap();
    machine.advance(3_000);
    assert_eq!(machine.metadata().current_time_ms, 2_500);
    assert_eq!(
        machine.metadata().playback_state,
        MediaPlaybackState::Paused
    );

    machine
        .apply_command(
            MediaCommand::from_action(ACTION_MEDIA_SEEK, &json!({ "position_ms": 4_500 })).unwrap(),
        )
        .unwrap();
    assert!(machine.active_cue().is_none());

    machine
        .apply_command(
            MediaCommand::from_action(ACTION_MEDIA_SEEK, &json!({ "position_ms": 99_999 }))
                .unwrap(),
        )
        .unwrap();
    assert_eq!(machine.metadata().current_time_ms, 10_000);

    machine.apply_command(MediaCommand::Play).unwrap();
    machine.advance(100);
    assert_eq!(machine.metadata().playback_state, MediaPlaybackState::Ended);
    assert_eq!(machine.metadata().current_time_ms, 10_000);

    machine
        .apply_command(MediaCommand::Seek { position_ms: 6_000 })
        .unwrap();
    assert_eq!(
        machine.metadata().playback_state,
        MediaPlaybackState::Paused
    );
    assert_eq!(
        machine.active_cue().map(|(_, c)| c.text.as_str()),
        Some("跨端渲染同步完成")
    );

    machine
        .apply_command(
            MediaCommand::from_action(ACTION_MEDIA_SELECT_TRACK, &json!({ "track_id": "en" }))
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        machine
            .active_cue()
            .map(|(t, c)| (t.id.as_str(), c.text.as_str())),
        Some(("en", "Cross-platform sync ready"))
    );
    assert!(machine.metadata().tracks[2].active);

    machine
        .apply_command(MediaCommand::SelectTrack { track_id: None })
        .unwrap();
    assert!(machine.active_cue().is_none());

    machine
        .apply_command(
            MediaCommand::from_action(
                ACTION_MEDIA_SET_VOLUME,
                &json!({ "volume": 1.8, "muted": true }),
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(machine.metadata().volume, 1.0);
    assert!(machine.metadata().muted);

    machine.apply_command(MediaCommand::Play).unwrap();
    machine.advance(10_000);
    assert_eq!(machine.metadata().playback_state, MediaPlaybackState::Ended);
    machine.apply_command(MediaCommand::Play).unwrap();
    assert_eq!(
        machine.metadata().playback_state,
        MediaPlaybackState::Playing
    );
    assert_eq!(machine.metadata().current_time_ms, 0);
}

#[test]
fn synthetic_provider_emits_deterministic_frames_dedupes_unchanged_and_updates_on_control() {
    let key = SemanticKey::new("media/player").unwrap();
    let mut p1 = SyntheticMediaProvider::with_frame_size(64, 36);
    let mut p2 = SyntheticMediaProvider::with_frame_size(64, 36);

    p1.open(&key, sample_metadata()).unwrap();
    p2.open(&key, sample_metadata()).unwrap();

    let f1 = p1.poll_video_frame(&key).unwrap().expect("initial frame");
    let f2 = p2.poll_video_frame(&key).unwrap().expect("initial frame 2");
    assert_eq!(
        f1, f2,
        "identical inputs must yield byte-identical RGBA8 frames"
    );

    assert!(p1.poll_video_frame(&key).unwrap().is_none());

    let idle_top = &f1.rgba[0..4];
    p1.apply_command(&key, MediaCommand::Play).unwrap();
    p1.advance(&key, 3_000).unwrap();
    let playing_frame = p1
        .poll_video_frame(&key)
        .unwrap()
        .expect("playing frame produced");
    assert_eq!(playing_frame.pts_ms, 3_000);
    assert_ne!(idle_top, &playing_frame.rgba[0..4]);
    assert_eq!(&playing_frame.rgba[0..4], &[35, 195, 95, 255]);

    p1.apply_command(&key, MediaCommand::Seek { position_ms: 8_000 })
        .unwrap();
    let seeked_frame = p1
        .poll_video_frame(&key)
        .unwrap()
        .expect("seeked frame produced");
    assert_ne!(playing_frame.rgba, seeked_frame.rgba);
}

#[test]
fn texture_registry_and_backend_registry_preserve_namespace_and_fallback_contracts() {
    let registry = MediaTextureRegistry::new();
    let k1 = SemanticKey::new("studio/video:1").unwrap();
    let k2 = SemanticKey::new("studio/video:2").unwrap();

    let id1 = registry.get_or_allocate(&k1);
    let id1_again = registry.get_or_allocate(&k1);
    let id2 = registry.get_or_allocate(&k2);

    assert_eq!(id1, id1_again);
    assert_ne!(id1, id2);
    assert!(id1.0 <= MAX_EXTERNAL_MEDIA_IMAGE_ID);
    assert!(id2.0 <= MAX_EXTERNAL_MEDIA_IMAGE_ID);
    assert_eq!(registry.key_for(id1), Some(k1.clone()));
    assert_eq!(registry.len(), 2);

    let backends = MediaBackendRegistry::with_builtin_backends();
    assert_eq!(backends.available_backends(), vec!["noop", "synthetic"]);

    let mut noop = backends.create("noop").expect("noop backend");
    assert_eq!(noop.capabilities().video, MediaRenderMode::FallbackSummary);
    noop.open(&k1, sample_metadata()).unwrap();
    assert!(noop.poll_video_frame(&k1).unwrap().is_none());
    assert_eq!(NoopMediaProvider::new().name(), "noop");
}
