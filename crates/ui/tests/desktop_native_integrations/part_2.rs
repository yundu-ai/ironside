use super::*;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn winit_host_trackpad_pinch_and_rotation_gestures_dispatch_scaled_events() {
    struct GestureCanvas {
        events: Arc<Mutex<Vec<(GestureKind, KeyModifiers)>>>,
        zoom_ticks: Signal<usize>,
    }

    impl Component for GestureCanvas {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let events = Arc::clone(&self.events);
            let zoom_ticks = self.zoom_ticks;
            ctx.on_event(move |event| {
                if let Event::Gesture(g) = event {
                    events.lock().unwrap().push((g.kind.clone(), g.modifiers));
                    zoom_ticks.set(zoom_ticks.get() + 1);
                }
                EventPropagation::Continue
            });
            WidgetNode::container(vec![WidgetNode::text(format!(
                "ticks={}",
                self.zoom_ticks.get()
            ))])
            .with_style(Style {
                width: Some(400.0),
                height: Some(300.0),
                ..Style::default()
            })
        }
    }

    let recorded = Arc::new(Mutex::new(Vec::new()));
    let zoom_ticks = Signal::new(0usize);
    let mut app = DesktopApp::new(
        GestureCanvas {
            events: Arc::clone(&recorded),
            zoom_ticks,
        },
        Size::new(400.0, 300.0),
        2.0,
    );

    let mods = KeyModifiers {
        ctrl: true,
        ..KeyModifiers::default()
    };

    // NaN / infinite deltas are safely ignored without dispatching or panicking.
    assert!(!WinitHost::dispatch_pinch_gesture(
        &mut app,
        (200.0, 120.0),
        f64::NAN,
        mods
    ));
    assert!(!WinitHost::dispatch_rotation_gesture(
        &mut app,
        (200.0, 120.0),
        f32::INFINITY,
        mods
    ));

    // Valid pinch & rotation at physical (200, 120) on scale=2.0 -> logical center (100, 60).
    assert!(WinitHost::dispatch_pinch_gesture(
        &mut app,
        (200.0, 120.0),
        0.25,
        mods
    ));
    assert!(WinitHost::dispatch_rotation_gesture(
        &mut app,
        (200.0, 120.0),
        90.0,
        mods
    ));
    assert_eq!(zoom_ticks.get(), 2);

    let list = recorded.lock().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        list[0],
        (
            GestureKind::Pinch {
                scale: 1.25,
                delta: 0.25,
                center: (100.0, 60.0),
            },
            mods,
        )
    );
    match &list[1] {
        (GestureKind::Rotate { angle_rad, center }, got_mods) => {
            assert!((*angle_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
            assert_eq!(*center, (100.0, 60.0));
            assert_eq!(*got_mods, mods);
        }
        other => panic!("expected GestureKind::Rotate, got {other:?}"),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn winit_host_deep_link_hooks_and_custom_native_islands_integrate_cleanly() {
    let args = vec![
        "/Applications/Ironside.app/Contents/MacOS/ironside".to_string(),
        "ironside://workspace/item%207?panel=inspect&lang=%E4%B8%AD%E6%96%87#top".to_string(),
        "https://ignored.invalid".to_string(),
    ];
    let links = WinitHost::extract_launch_deep_links(&args, &["ironside"]);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].host.as_deref(), Some("workspace"));
    assert_eq!(links[0].path, "/item 7");
    assert_eq!(links[0].query_param("lang"), Some("中文"));
    assert_eq!(links[0].fragment.as_deref(), Some("top"));
    assert_eq!(
        WinitHost::parse_deep_link("ironside://open/ok"),
        DeepLinkUri::parse("ironside://open/ok")
    );

    let reg = UrlSchemeRegistration::new(
        "ironside",
        "Ironside",
        "rs.ironside.app",
        "/usr/bin/ironside",
    );
    assert!(
        reg.to_macos_info_plist_fragment()
            .contains("CFBundleURLTypes")
    );
    assert!(
        reg.to_linux_desktop_entry()
            .contains("MimeType=x-scheme-handler/ironside;")
    );
    assert!(
        reg.to_windows_registry_script()
            .contains(r"Software\Classes\ironside")
    );

    // Custom native view islands automatically hide when modal overlays open.
    struct ModalCustomHost {
        modal_open: Signal<bool>,
    }
    impl Component for ModalCustomHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let mut children = vec![WidgetNode::placeholder("webview").with_style(Style {
                width: Some(300.0),
                height: Some(200.0),
                ..Style::default()
            })];
            if self.modal_open.get() {
                children.push(WidgetNode::overlay(
                    OverlaySpec::modal(),
                    WidgetNode::container(vec![WidgetNode::text("Dialog")]).with_style(Style {
                        width: Some(120.0),
                        height: Some(80.0),
                        ..Style::default()
                    }),
                ));
            }
            WidgetNode::container(children).with_style(Style {
                width: Some(320.0),
                height: Some(240.0),
                ..Style::default()
            })
        }
    }

    let modal_open = Signal::new(false);
    let mut app = DesktopApp::new(ModalCustomHost { modal_open }, Size::new(320.0, 240.0), 1.0);
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    let custom_views = [NativeCustomViewState::new(
        WidgetId::new(200),
        NativeViewKind::WebView {
            url: "https://ironside.rs/docs".into(),
        },
        Rect::new(0.0, 0.0, 300.0, 200.0),
    )];

    WinitHost::sync_custom_native_islands(&app, &mut manager, &custom_views)
        .expect("create webview island");
    assert_eq!(manager.live_custom_count(), 1);
    manager.host_mut().clear_calls();

    modal_open.set(true);
    app.flush_external_updates();
    WinitHost::sync_custom_native_islands(&app, &mut manager, &custom_views)
        .expect("hide webview under modal");
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::UpdateCustomView {
            id: WidgetId::new(200),
            frame: Rect::new(0.0, 0.0, 300.0, 200.0),
            visible: false,
        }]
    );
}

#[test]
fn desktop_taskbar_hotkeys_and_x11_unicode_helpers_are_consistent_across_targets() {
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Normal(0.42)),
        Some("42%".to_string())
    );
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Indeterminate),
        Some("…".to_string())
    );
    assert_eq!(
        format_dock_badge_label(TaskbarProgressState::Error(0.2)),
        Some("!".to_string())
    );
    assert_eq!(format_dock_badge_label(TaskbarProgressState::None), None);
    assert_eq!(
        map_windows_progress(TaskbarProgressState::Normal(0.5)),
        (2, Some(5_000))
    );

    let mut hotkeys = GlobalHotkeyManager::in_memory();
    hotkeys
        .register(GlobalHotkeySpec::new(
            1,
            PlatformModifiers {
                ctrl: true,
                shift: true,
                ..PlatformModifiers::default()
            },
            "K",
        ))
        .expect("register in-memory hotkey");
    assert_eq!(hotkeys.list().len(), 1);
    assert_eq!(map_windows_virtual_key("K"), Ok(0x4B));
    assert_eq!(map_macos_keycode("K"), Ok(40));
    assert_eq!(map_x11_keysym("K"), Ok(u32::from(b'k')));
    assert_eq!(hotkeys.unregister(1), Ok(true));

    // X11 image_text16 Char2b encoding preserves BMP Unicode characters (no '?' fallback).
    assert_eq!(
        encode_x11_char2b_pairs("café中文"),
        vec![
            [0x00, b'c'],
            [0x00, b'a'],
            [0x00, b'f'],
            [0x00, 0xE9],
            [0x4E, 0x2D],
            [0x65, 0x87],
        ]
    );
}
