use ironside_core::a11y::AccessibilityPreferences;
use ironside_core::agent::{
    ActionRequest, Actor, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
    DispatchOutcome,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_kernel::{AgentKernel, KernelConfig};
use ironside_platform::WindowConfig;
use ironside_reactivity::signal;
use ironside_ui::{
    TearOffTransport, WindowRegistry, WindowRole,
    widget::{
        DockDropZone, DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, DockWorkspace,
        DockWorkspaceApp, ThemeMode, text,
    },
};
use serde_json::json;

struct PanelView(&'static str);

impl Component for PanelView {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        text(self.0)
    }
}

#[test]
fn dock_layout_five_way_docking_json_roundtrip_and_kernel_actions() {
    let initial = DockLayoutState::new(DockNode::split(
        "root_split",
        DockSplitAxis::Horizontal,
        0.3,
        DockNode::tabs(
            "left_group",
            vec![
                DockPanelSpec::new("explorer", "Explorer"),
                DockPanelSpec::new("search", "Search"),
            ],
        ),
        DockNode::tabs(
            "main_group",
            vec![
                DockPanelSpec::new("editor", "Editor"),
                DockPanelSpec::new("terminal", "Terminal"),
            ],
        ),
    ));

    // Reorder tabs, resize split, collapse, maximize, five-way dock, and verify lossless JSON round-trip.
    let mut state = initial;
    assert!(state.reorder_tab("left_group", 0, 1));
    assert!(state.resize_split("root_split", 0.4));
    assert!(state.toggle_collapse("left_group"));
    assert!(state.toggle_collapse("left_group"));
    assert!(state.toggle_maximize("editor"));
    assert_eq!(state.maximized_panel.as_deref(), Some("editor"));
    assert!(state.toggle_maximize("editor"));
    assert_eq!(state.maximized_panel, None);

    // Five-way cross-group docking: move `terminal` to Bottom of `main_group`.
    assert!(state.dock_panel("terminal", "main_group", DockDropZone::Bottom));
    assert_eq!(state.panel_ids().len(), 4);

    let json = state.to_json().expect("serialize dock state");
    let restored = DockLayoutState::from_json(&json).expect("deserialize dock state");
    assert_eq!(restored, state);

    // Mount DockWorkspace widget with reactive state cleanly.
    let mut rt = ironside_engine::runtime::Runtime::new();
    rt.mount(DockWorkspace::new(signal(state.clone()), |id, _| {
        text(format!("Panel {id}"))
    }));
    assert!(!rt.widget_tree().unwrap().is_empty());

    // AgentKernel orchestrates dock workspace via semantic Actions.
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("dock.*"),
    );
    let mut kernel = AgentKernel::mount_with_config(
        DockWorkspaceApp::new(state),
        KernelConfig {
            policy,
            ..KernelConfig::default()
        },
    )
    .unwrap();
    let res = kernel
        .dispatch(ActionRequest::new(
            Actor::agent("workspace-agent"),
            "dock.toggle_maximize",
            json!({ "panel_id": "explorer" }),
        ))
        .unwrap();
    assert!(matches!(res, DispatchOutcome::Applied(_)));
    assert!(kernel.semantic_tree().len() >= 5);
}

#[test]
fn multi_window_roles_independent_focus_a11y_roots_theme_sync_and_wayland_tear_off() {
    let mut reg = WindowRegistry::new(true);
    let main_win = reg
        .create_window_with_role(
            WindowConfig::new("Main", 1280, 800),
            WindowRole::Main,
            None,
            PanelView("Main Window"),
            1.0,
        )
        .unwrap();
    let doc_win = reg
        .create_window_with_role(
            WindowConfig::new("Doc", 900, 700),
            WindowRole::Document,
            Some(main_win),
            PanelView("Doc Window"),
            1.0,
        )
        .unwrap();
    let modal_win = reg
        .create_window_with_role(
            WindowConfig::new("Modal", 420, 260),
            WindowRole::ModalChild,
            Some(main_win),
            PanelView("Modal Window"),
            1.0,
        )
        .unwrap();
    let popup_win = reg
        .create_window_with_role(
            WindowConfig::new("Popup", 220, 120),
            WindowRole::Popup,
            Some(doc_win),
            PanelView("Popup Window"),
            1.0,
        )
        .unwrap();

    assert_eq!(reg.get(main_win).unwrap().role, WindowRole::Main);
    assert_eq!(reg.get(doc_win).unwrap().role, WindowRole::Document);
    assert_eq!(reg.get(modal_win).unwrap().role, WindowRole::ModalChild);
    assert_eq!(reg.get(popup_win).unwrap().role, WindowRole::Popup);

    // Every window has a distinct independent accessibility root ID and independent focus chain.
    assert_ne!(
        reg.get(main_win).unwrap().a11y_root_id,
        reg.get(doc_win).unwrap().a11y_root_id
    );

    // Shared theme & accessibility preferences propagate across all live windows.
    let prefs = AccessibilityPreferences {
        high_contrast: true,
        reduced_motion: true,
        ..AccessibilityPreferences::default()
    };
    reg.broadcast_theme_and_preferences(ThemeMode::Light, prefs);
    assert!(reg.get(main_win).unwrap().app.runtime().reduced_motion());
    assert!(reg.get(doc_win).unwrap().app.runtime().reduced_motion());

    // Tear off a docked panel into a standalone UtilityPanel window using Wayland fallback transport,
    // then re-dock it back seamlessly.
    let mut dock = DockLayoutState::new(DockNode::tabs(
        "main_group",
        vec![
            DockPanelSpec::new("editor", "Editor"),
            DockPanelSpec::new("inspector", "Inspector"),
        ],
    ));
    let transport = TearOffTransport::for_display_server(true);
    assert_eq!(transport, TearOffTransport::WaylandXdgToplevelFallback);

    let detached = reg
        .tear_off_panel(
            main_win,
            &mut dock,
            "inspector",
            WindowConfig::new("Inspector", 400, 600),
            transport,
            PanelView("Detached Inspector"),
            1.0,
        )
        .unwrap();
    assert_eq!(
        reg.get(detached.window).unwrap().role,
        WindowRole::UtilityPanel
    );
    assert_eq!(dock.panel_ids(), vec!["editor".to_string()]);
    assert_eq!(
        reg.detached_panel(detached.window).unwrap().transport,
        TearOffTransport::WaylandXdgToplevelFallback
    );

    assert!(
        reg.redock_detached_window(
            detached.window,
            &mut dock,
            "main_group",
            DockDropZone::Right
        )
        .unwrap()
    );
    assert!(reg.get(detached.window).is_none());
    assert_eq!(dock.panel_ids().len(), 2);
}
