use super::*;

#[test]
fn desktop_menu_and_tray_specs_capture_nested_entries_and_tooltips() {
    let menu = AppMenuSpec::new()
        .submenu(
            "File",
            vec![
                MenuEntrySpec::item("file.open", "Open..."),
                MenuEntrySpec::separator(),
                MenuEntrySpec::disabled_item("file.save_as", "Save As..."),
            ],
        )
        .item("app.quit", "Quit", true);

    assert_eq!(
        menu.item_ids(),
        vec!["file.open", "file.save_as", "app.quit"]
    );

    let tray = TrayConfig::new("Ironside Desktop").with_menu(menu.clone());
    assert_eq!(tray.tooltip, "Ironside Desktop");
    assert_eq!(tray.menu, Some(menu));

    #[cfg(all(
        feature = "desktop-menus",
        any(target_os = "macos", target_os = "windows")
    ))]
    {
        if let Ok(native_menu) = ironside_platform::desktop_services::build_muda_menu(
            tray.menu.as_ref().expect("tray menu"),
        ) {
            assert_eq!(native_menu.items().len(), 2);
        }
    }

    #[cfg(all(
        feature = "desktop-tray",
        any(target_os = "macos", target_os = "windows")
    ))]
    {
        let bare = TrayConfig::new("Bare Tray");
        assert!(ironside_platform::desktop_services::build_tray_icon_builder(&bare).is_ok());
    }
}

#[test]
fn desktop_notification_escaping_protects_all_os_command_builders() {
    let spec = NotificationSpec::new("Deploy \"v0.6\" & <ok>", "C:\\tmp\\'done'\nNext")
        .with_subtitle("Stage: 'prod'");

    let osascript = build_macos_osascript(&spec);
    assert!(osascript.contains(r#"title "Deploy \"v0.6\" & <ok>""#));
    assert!(osascript.contains(r#"subtitle "Stage: 'prod'""#));
    assert!(osascript.contains(r#"C:\\tmp\\'done'\nNext"#));
    assert_eq!(escape_applescript_string("a\"b\\c"), r#"a\"b\\c"#);

    let linux_args = build_linux_notify_send_args(&NotificationSpec::new("-i alert", "Body"));
    assert_eq!(linux_args, vec!["--", "-i alert", "Body"]);

    let ps = build_windows_powershell_script(&spec);
    assert!(!ps.contains('\n'));
    assert!(ps.contains("&quot;v0.6&quot; &amp; &lt;ok&gt;"));
    assert!(ps.contains("Stage: &apos;prod&apos;"));
    assert_eq!(
        escape_windows_toast_text("a'b<c>&\"d\""),
        "a&apos;b&lt;c&gt;&amp;&quot;d&quot;"
    );

    let empty = NotificationSpec::new(" ", "\t");
    assert!(send_desktop_notification(&empty).is_err());
}

#[test]
fn window_controller_request_user_attention_rejects_unsupported_hosts() {
    struct UnsupportedController;
    impl WindowController for UnsupportedController {
        fn show(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn hide(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn focus(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn set_title(&self, _title: &str) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn set_minimized(&self, _minimized: bool) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn set_always_on_top(&self, _always_on_top: bool) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn drag_window(&self) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn set_taskbar_progress(
            &self,
            _state: TaskbarProgressState,
        ) -> Result<(), WindowControlError> {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn raw_window_handle(
            &self,
        ) -> Result<ironside_platform::raw_window_handle::RawWindowHandle, WindowControlError>
        {
            Err(WindowControlError::Unsupported("stub"))
        }
        fn raw_display_handle(
            &self,
        ) -> Result<ironside_platform::raw_window_handle::RawDisplayHandle, WindowControlError>
        {
            Err(WindowControlError::Unsupported("stub"))
        }
    }

    let stub = UnsupportedController;
    assert!(matches!(
        stub.request_user_attention(false),
        Err(WindowControlError::Unsupported(_))
    ));
    assert!(matches!(
        stub.request_user_attention(true),
        Err(WindowControlError::Unsupported(_))
    ));

    #[cfg(feature = "wasm-debug-host")]
    {
        let web = WebWindowController;
        assert!(matches!(
            web.request_user_attention(false),
            Err(WindowControlError::Unsupported(_))
        ));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn winit_host_touch_and_drop_helpers_deliver_touch_and_classified_drops() {
    struct SurfaceProbe {
        touch_clicks: Signal<usize>,
        last_pointer_type: Arc<Mutex<Option<PointerType>>>,
        drops: Arc<Mutex<Vec<DropPayload>>>,
    }

    impl Component for SurfaceProbe {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            let last_pt = Arc::clone(&self.last_pointer_type);
            let drops = Arc::clone(&self.drops);
            let clicks = self.touch_clicks;
            ctx.on_event(move |event| {
                match event {
                    Event::Pointer(p) => {
                        *last_pt.lock().unwrap() = Some(p.pointer_type);
                        if p.kind == PointerEventKind::Down && p.pointer_type == PointerType::Touch
                        {
                            clicks.set(clicks.get() + 1);
                        }
                    }
                    Event::ExternalDrop(d) => {
                        if let ExternalDropKind::Drop { payload, .. } = &d.kind {
                            drops.lock().unwrap().push(payload.clone());
                        }
                    }
                    _ => {}
                }
                EventPropagation::Continue
            });
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(320.0),
                height: Some(240.0),
                ..Style::default()
            })
        }
    }

    let touch_clicks = Signal::new(0usize);
    let last_pointer_type = Arc::new(Mutex::new(None));
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut app = DesktopApp::new(
        SurfaceProbe {
            touch_clicks,
            last_pointer_type: Arc::clone(&last_pointer_type),
            drops: Arc::clone(&drops),
        },
        Size::new(320.0, 240.0),
        2.0,
    );

    let mods = KeyModifiers::default();
    let _ = WinitHost::dispatch_touch(
        &mut app,
        winit::event::TouchPhase::Started,
        40.0,
        40.0,
        mods,
    );
    let _ = WinitHost::dispatch_touch(&mut app, winit::event::TouchPhase::Ended, 40.0, 40.0, mods);
    assert_eq!(touch_clicks.get(), 1);
    assert_eq!(*last_pointer_type.lock().unwrap(), Some(PointerType::Touch));

    assert_eq!(
        WinitHost::classify_drop_text("file:///tmp/demo%201.txt\n", 1),
        Some(DropPayload::Files(vec![
            ironside_engine::runtime::DroppedFile {
                name: "demo 1.txt".into(),
                path: Some("/tmp/demo 1.txt".into()),
                size: None,
                handle: 1,
            }
        ]))
    );
    let _ = WinitHost::dispatch_dropped_text(
        &mut app,
        (20.0, 20.0),
        "https://ironside.rs/download.tar.zst",
        true,
        2,
    );
    let _ = WinitHost::dispatch_dropped_text(&mut app, (20.0, 20.0), "plain note", true, 3);

    assert_eq!(
        *drops.lock().unwrap(),
        vec![
            DropPayload::Url("https://ironside.rs/download.tar.zst".into()),
            DropPayload::Text("plain note".into()),
        ]
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn winit_host_native_island_sync_hides_and_blurs_under_modal_overlay() {
    struct OverlayRoot {
        modal_open: Signal<bool>,
    }

    impl Component for OverlayRoot {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let mut children = vec![WidgetNode::placeholder("island").with_style(Style {
                width: Some(160.0),
                height: Some(32.0),
                ..Style::default()
            })];
            if self.modal_open.get() {
                children.push(WidgetNode::overlay(
                    OverlaySpec::modal(),
                    WidgetNode::container(vec![WidgetNode::text("Modal")]).with_style(Style {
                        width: Some(120.0),
                        height: Some(60.0),
                        ..Style::default()
                    }),
                ));
            }
            WidgetNode::container(children).with_style(Style {
                width: Some(300.0),
                height: Some(200.0),
                ..Style::default()
            })
        }
    }

    let modal_open = Signal::new(false);
    let mut app = DesktopApp::new(OverlayRoot { modal_open }, Size::new(300.0, 200.0), 1.0);
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    let island = [NativeTextInputState::new(
        WidgetId::new(100),
        Rect::new(0.0, 0.0, 160.0, 32.0),
        "draft",
        "type",
    )];

    WinitHost::sync_native_islands(&app, &mut manager, &island);
    manager.on_native_focus(WidgetId::new(100));
    manager.host_mut().clear_calls();

    modal_open.set(true);
    app.flush_external_updates();
    WinitHost::sync_native_islands(&app, &mut manager, &island);

    assert_eq!(manager.native_focused(), None);
    assert!(manager.host().calls().iter().any(|c| matches!(
        c,
        NativeHostCall::Blur { id } if *id == WidgetId::new(100)
    )));
    assert!(manager.host().calls().iter().any(|c| matches!(
        c,
        NativeHostCall::SetVisible { id, visible: false } if *id == WidgetId::new(100)
    )));
}

#[cfg(all(feature = "a11y-accesskit", not(target_arch = "wasm32")))]
#[test]
fn winit_host_a11y_action_and_incremental_updates_work_on_plain_child_windows() {
    use ironside_core::semantic::SemanticKey;
    use ironside_platform::a11y::accesskit;
    use ironside_widget::Button;

    let count = Signal::new(0usize);
    let count_cb = count;
    let mut child_app = DesktopApp::new(
        Button::new("Increment")
            .semantic_key(SemanticKey::new("child/inc").unwrap())
            .on_click(move || count_cb.set(count_cb.get() + 1)),
        Size::new(240.0, 100.0),
        2.0,
    );

    let initial = child_app
        .take_a11y_update(true)
        .expect("child plain Component window produces initial a11y tree");
    assert!(initial.is_full_tree);

    let node_id = child_app
        .current_a11y_tree()
        .unwrap()
        .id_for_key(&SemanticKey::new("child/inc").unwrap())
        .unwrap();
    let req = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(node_id.value()),
        data: None,
    };
    assert!(WinitHost::dispatch_accesskit_action(&mut child_app, &req));
    assert_eq!(count.get(), 1);
}
