use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::geometry::{Rect, Size};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::{
    DropPayload, DroppedFile, ExternalDropKind, Modifiers as KeyModifiers, PointerEventKind,
    PointerType,
};
use ironside_platform::{
    MockNativeViewHost, NativeHostCall, NativeIslandManager, NativeTextInputState, WindowConfig,
    WindowHandle,
};
use ironside_widget::SystemColorScheme;
use winit::event::TouchPhase;
use winit::window::Theme;

use super::events::resolve_close_action_policy;
use super::input::{
    classify_desktop_drop_path, classify_desktop_drop_text, dispatch_touch_to_app,
    map_winit_touch_phase,
};
use super::{WinitHost, build_window_attributes, map_winit_theme};
use crate::desktop_host::{CloseAction, DesktopApp};

#[test]
fn maps_winit_themes_to_system_color_scheme() {
    assert_eq!(map_winit_theme(Theme::Light), SystemColorScheme::Light);
    assert_eq!(map_winit_theme(Theme::Dark), SystemColorScheme::Dark);
}

#[test]
fn build_window_attributes_applies_child_window_config_and_hides_start_minimized() {
    let config = WindowConfig::new("Drop Target", 220, 156)
        .with_min_size(220, 156)
        .with_resizable(false)
        .with_decorations(false)
        .with_always_on_top(true)
        .with_start_minimized(true);

    let attrs = build_window_attributes(&config);
    assert_eq!(attrs.title, "Drop Target");
    assert!(!attrs.resizable);
    assert!(!attrs.decorations);
    assert!(!attrs.visible);
    assert_eq!(attrs.window_level, winit::window::WindowLevel::AlwaysOnTop);
    assert!(attrs.min_inner_size.is_some());
}

#[test]
fn close_action_policy_prefers_per_window_hook_then_primary_hook_then_close_default() {
    let primary = WindowHandle(1);
    let child = WindowHandle(2);

    // Per-window hook takes precedence for both primary and child windows.
    assert_eq!(
        resolve_close_action_policy(
            primary,
            true,
            Some(|h: WindowHandle| if h == primary {
                CloseAction::Hide
            } else {
                CloseAction::Ignore
            }),
            Some(|| CloseAction::Close),
        ),
        CloseAction::Hide
    );
    assert_eq!(
        resolve_close_action_policy(
            child,
            false,
            Some(|h: WindowHandle| if h == primary {
                CloseAction::Hide
            } else {
                CloseAction::Ignore
            }),
            Some(|| CloseAction::Hide),
        ),
        CloseAction::Ignore
    );

    // Legacy single-window hook applies only to the primary window; child defaults to Close.
    assert_eq!(
        resolve_close_action_policy::<fn(WindowHandle) -> CloseAction, _>(
            primary,
            true,
            None,
            Some(|| CloseAction::Hide),
        ),
        CloseAction::Hide
    );
    assert_eq!(
        resolve_close_action_policy::<fn(WindowHandle) -> CloseAction, _>(
            child,
            false,
            None,
            Some(|| CloseAction::Hide),
        ),
        CloseAction::Close
    );
}

type PointerRecord = (PointerEventKind, PointerType, (f32, f32));

struct TouchAndDropProbe {
    pointers: Arc<Mutex<Vec<PointerRecord>>>,
    drops: Arc<Mutex<Vec<ExternalDropKind>>>,
}

impl Component for TouchAndDropProbe {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let pointers = Arc::clone(&self.pointers);
        let drops = Arc::clone(&self.drops);
        ctx.on_event(move |event| {
            match event {
                Event::Pointer(p) => {
                    pointers
                        .lock()
                        .unwrap()
                        .push((p.kind, p.pointer_type, p.position));
                }
                Event::ExternalDrop(d) => {
                    drops.lock().unwrap().push(d.kind.clone());
                }
                _ => {}
            }
            EventPropagation::Continue
        });
        WidgetNode::container(vec![]).with_style(Style {
            width: Some(300.0),
            height: Some(200.0),
            ..Style::default()
        })
    }
}

#[test]
fn winit_touch_phases_deliver_pointer_type_touch_with_scaled_coordinates() {
    assert_eq!(
        map_winit_touch_phase(TouchPhase::Started),
        PointerEventKind::Down
    );
    assert_eq!(
        map_winit_touch_phase(TouchPhase::Moved),
        PointerEventKind::Move
    );
    assert_eq!(
        map_winit_touch_phase(TouchPhase::Ended),
        PointerEventKind::Up
    );
    assert_eq!(
        map_winit_touch_phase(TouchPhase::Cancelled),
        PointerEventKind::Cancel
    );

    let pointers = Arc::new(Mutex::new(Vec::new()));
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut app = DesktopApp::new(
        TouchAndDropProbe {
            pointers: Arc::clone(&pointers),
            drops: Arc::clone(&drops),
        },
        Size::new(300.0, 200.0),
        2.0,
    );

    let mods = KeyModifiers::default();
    let _ = dispatch_touch_to_app(&mut app, TouchPhase::Started, 80.0, 60.0, mods);
    let _ = dispatch_touch_to_app(&mut app, TouchPhase::Moved, 100.0, 60.0, mods);
    let _ = dispatch_touch_to_app(&mut app, TouchPhase::Ended, 100.0, 60.0, mods);
    let _ = dispatch_touch_to_app(&mut app, TouchPhase::Cancelled, 100.0, 60.0, mods);

    let recorded = pointers.lock().unwrap();
    let touch_events: Vec<(PointerEventKind, (f32, f32))> = recorded
        .iter()
        .filter(|(_, ty, _)| *ty == PointerType::Touch)
        .map(|(k, _, pos)| (*k, *pos))
        .collect();
    assert!(touch_events.contains(&(PointerEventKind::Down, (40.0, 30.0))));
    assert!(touch_events.contains(&(PointerEventKind::Move, (50.0, 30.0))));
    assert!(touch_events.contains(&(PointerEventKind::Up, (50.0, 30.0))));
    assert!(touch_events.contains(&(PointerEventKind::Cancel, (50.0, 30.0))));
}

#[test]
fn desktop_drop_helpers_decode_paths_uri_lists_urls_and_plain_text() {
    let regular = classify_desktop_drop_path(PathBuf::from("/tmp/report.pdf"), 7);
    assert_eq!(
        regular,
        DropPayload::Files(vec![DroppedFile {
            name: "report.pdf".into(),
            path: Some(PathBuf::from("/tmp/report.pdf")),
            size: None,
            handle: 7,
        }])
    );

    let file_uri = classify_desktop_drop_path(PathBuf::from("file:///tmp/my%20doc.txt"), 8);
    assert_eq!(
        file_uri,
        DropPayload::Files(vec![DroppedFile {
            name: "my doc.txt".into(),
            path: Some(PathBuf::from("/tmp/my doc.txt")),
            size: None,
            handle: 8,
        }])
    );

    let url_uri = classify_desktop_drop_path(PathBuf::from("https://ironside.rs/release.zip"), 9);
    assert_eq!(
        url_uri,
        DropPayload::Url("https://ironside.rs/release.zip".into())
    );

    assert_eq!(
        classify_desktop_drop_text("  https://example.com/a.tar.gz  ", 1),
        Some(DropPayload::Url("https://example.com/a.tar.gz".into()))
    );
    assert_eq!(
        classify_desktop_drop_text("hello desktop drop", 1),
        Some(DropPayload::Text("hello desktop drop".into()))
    );
    assert_eq!(classify_desktop_drop_text("   \n ", 1), None);

    let pointers = Arc::new(Mutex::new(Vec::new()));
    let drops = Arc::new(Mutex::new(Vec::new()));
    let mut app = DesktopApp::new(
        TouchAndDropProbe {
            pointers,
            drops: Arc::clone(&drops),
        },
        Size::new(300.0, 200.0),
        2.0,
    );
    let _ = WinitHost::dispatch_dropped_text(
        &mut app,
        (60.0, 40.0),
        "https://ironside.rs/asset.bin",
        true,
        10,
    );
    assert_eq!(
        *drops.lock().unwrap(),
        vec![ExternalDropKind::Drop {
            payload: DropPayload::Url("https://ironside.rs/asset.bin".into()),
            position: (30.0, 20.0),
        }]
    );
}

#[test]
fn winit_host_sync_native_islands_reconciles_against_mock_host() {
    let app = DesktopApp::new(
        ironside_core::component::VoidComponent,
        Size::new(400.0, 200.0),
        1.0,
    );
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    let desired = [NativeTextInputState::new(
        WidgetId::new(42),
        Rect::new(10.0, 12.0, 180.0, 32.0),
        "hello",
        "search",
    )];
    WinitHost::sync_native_islands(&app, &mut manager, &desired);
    assert_eq!(manager.live_count(), 1);
    assert!(matches!(
        manager.host().calls(),
        [NativeHostCall::Create { id, .. }] if *id == WidgetId::new(42)
    ));
}

#[cfg(feature = "a11y-accesskit")]
#[test]
fn accesskit_action_dispatch_works_on_standalone_component_windows() {
    use ironside_core::semantic::SemanticKey;
    use ironside_platform::a11y::accesskit;
    use ironside_reactivity::Signal;
    use ironside_widget::Button;

    let clicks = Signal::new(0usize);
    let clicks_cb = clicks;
    let mut app = DesktopApp::new(
        Button::new("Child Action")
            .semantic_key(SemanticKey::new("child/action").unwrap())
            .on_click(move || clicks_cb.set(clicks_cb.get() + 1)),
        Size::new(280.0, 100.0),
        2.0,
    );

    // Fetch node ID from snapshot without having called `take_a11y_update` first, simulating
    // an AccessKit ActionRequested arriving on a newly opened plain Component child window.
    let tree = app.a11y_tree().expect("standalone a11y tree");
    let node_id = tree
        .id_for_key(&SemanticKey::new("child/action").unwrap())
        .expect("button node id");

    let req = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(node_id.value()),
        data: None,
    };
    assert!(WinitHost::dispatch_accesskit_action(&mut app, &req));
    assert_eq!(clicks.get(), 1);
}
