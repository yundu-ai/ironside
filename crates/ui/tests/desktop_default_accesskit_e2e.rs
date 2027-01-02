//! End-to-end tests proving that default desktop builds of `ironside-ui` automatically enable
//! `a11y-accesskit`, export AccessKit trees carrying stable `SemanticKey` author IDs, apply
//! assistive technology actions (`Focus` / `SetValue` / `Click`) to update real application state,
//! and lay out narrow-viewport overlay `RichText` identically to the main tree under real
//! `CosmicTextMeasurer` (ADR-0040, ADR-0043, ADR-0053).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ironside_core::agent::{Actor, Revision};
use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode, WidgetSemantics};
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_platform::a11y::accesskit;
use ironside_reactivity::Signal;
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{
    DesktopApp, KernelSurface, SemanticRenderMetrics, WinitHost, from_accesskit_action,
    to_accesskit_update,
};
use ironside_widget::{Button, TextInput};

fn sk(raw: &str) -> SemanticKey {
    SemanticKey::new(raw).expect("valid semantic key")
}

fn verify_reachable_tree(
    ak: &accesskit::TreeUpdate,
) -> HashMap<accesskit::NodeId, &accesskit::Node> {
    assert_eq!(ak.tree_id, accesskit::TreeId::ROOT);
    let info = ak
        .tree
        .as_ref()
        .expect("full AccessKit update must carry TreeInfo");
    assert_eq!(info.toolkit_name.as_deref(), Some("Ironside"));

    let by_id: HashMap<accesskit::NodeId, &accesskit::Node> =
        ak.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let mut visited = HashSet::new();
    let mut stack = vec![info.root];
    while let Some(id) = stack.pop() {
        let node = by_id
            .get(&id)
            .unwrap_or_else(|| panic!("dangling AccessKit child {id:?}"));
        if visited.insert(id) {
            stack.extend_from_slice(node.children());
        }
    }
    assert_eq!(
        visited.len(),
        by_id.len(),
        "AccessKit tree must have zero orphan nodes"
    );
    by_id
}

struct StandaloneForm {
    editor: Signal<TextEditor>,
    clicks: Signal<usize>,
    submitted: Arc<Mutex<Vec<String>>>,
}

impl Component for StandaloneForm {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let editor = self.editor;
        let clicks = self.clicks;
        let submitted = Arc::clone(&self.submitted);

        let note = TextInput::new(editor)
            .semantic_key(sk("form/note"))
            .label("Release Note")
            .width(240.0)
            .height(36.0);
        let submit = Button::new("Publish")
            .semantic_key(sk("form/submit"))
            .on_click(move || {
                clicks.set(clicks.get() + 1);
                submitted.lock().unwrap().push(editor.get().text);
            });

        WidgetNode::container(vec![
            WidgetNode::component(note),
            WidgetNode::component(submit),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 12.0,
                ..FlexLayout::default()
            })),
            width: Some(360.0),
            height: Some(200.0),
            ..Style::default()
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn default_desktop_build_exports_standalone_accesskit_tree_and_applies_actions() {
    const {
        assert!(
            cfg!(feature = "a11y-accesskit"),
            "a11y-accesskit must be enabled in default desktop builds"
        );
    }

    let editor = Signal::new(TextEditor::new());
    let clicks = Signal::new(0usize);
    let submitted = Arc::new(Mutex::new(Vec::<String>::new()));

    let mut app = DesktopApp::new(
        StandaloneForm {
            editor,
            clicks,
            submitted: Arc::clone(&submitted),
        },
        Size::new(360.0, 200.0),
        2.0,
    );

    let full = app
        .take_a11y_update(true)
        .expect("default DesktopApp must emit initial full accessibility tree");
    assert!(full.is_full_tree);

    let ak_full = to_accesskit_update(&full, 2.0);
    let by_id = verify_reachable_tree(&ak_full);

    let tree = app.current_a11y_tree().expect("cached a11y tree");
    let note_id = accesskit::NodeId(tree.id_for_key(&sk("form/note")).unwrap().value());
    let submit_id = accesskit::NodeId(tree.id_for_key(&sk("form/submit")).unwrap().value());

    let note_node = by_id[&note_id];
    assert_eq!(note_node.author_id(), Some("form/note"));
    assert_eq!(note_node.role(), accesskit::Role::TextInput);
    assert!(note_node.supports_action(accesskit::Action::SetValue));
    let note_bounds = note_node.bounds().expect("note bounds");
    assert!(
        (note_bounds.x1 - note_bounds.x0 - 480.0).abs() < 1e-2,
        "240 logical px at 2x scale must export 480 physical px bounds, got {note_bounds:?}"
    );

    let submit_node = by_id[&submit_id];
    assert_eq!(submit_node.author_id(), Some("form/submit"));
    assert_eq!(submit_node.role(), accesskit::Role::Button);
    assert!(submit_node.supports_action(accesskit::Action::Click));

    // Focus -> SetValue -> Click driven exclusively through AccessKit ActionRequests.
    let focus_req = accesskit::ActionRequest {
        action: accesskit::Action::Focus,
        target_tree: accesskit::TreeId::ROOT,
        target_node: note_id,
        data: None,
    };
    assert!(from_accesskit_action(&focus_req, tree).is_some());
    assert!(WinitHost::dispatch_accesskit_action(&mut app, &focus_req));
    let focus_update = app
        .take_a11y_update(false)
        .expect("focus change must emit incremental a11y update");
    let ak_focus = to_accesskit_update(&focus_update, 2.0);
    assert!(ak_focus.tree.is_none());
    assert_eq!(ak_focus.focus, note_id);

    let set_val_req = accesskit::ActionRequest {
        action: accesskit::Action::SetValue,
        target_tree: accesskit::TreeId::ROOT,
        target_node: note_id,
        data: Some(accesskit::ActionData::Value("ship v0.6".into())),
    };
    assert!(WinitHost::dispatch_accesskit_action(&mut app, &set_val_req));
    assert_eq!(editor.get().text, "ship v0.6");

    let value_update = app
        .take_a11y_update(false)
        .expect("value mutation must emit incremental a11y update");
    let ak_value = to_accesskit_update(&value_update, 2.0);
    assert!(ak_value.tree.is_none());
    assert!(
        ak_value
            .nodes
            .iter()
            .any(|(id, n)| *id == note_id && n.value() == Some("ship v0.6")),
        "incremental AccessKit update must carry updated TextInput value on stable NodeId"
    );

    let click_req = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: submit_id,
        data: None,
    };
    assert!(WinitHost::dispatch_accesskit_action(&mut app, &click_req));
    assert_eq!(clicks.get(), 1);
    assert_eq!(*submitted.lock().unwrap(), vec!["ship v0.6".to_string()]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn default_desktop_build_kernel_app_exports_stable_semantic_keys_and_handles_accesskit_actions() {
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    let handle = KernelHandle::spawn(kernel);

    let (surface, sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("local-user").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        todo_view_overrides(),
    );
    let mut app = DesktopApp::with_kernel_sync(surface, sync.clone(), Size::new(820.0, 600.0), 2.0);

    let full = app
        .take_a11y_update(false)
        .expect("initial kernel-backed AccessKit tree");
    assert!(full.is_full_tree);
    let ak_full = to_accesskit_update(&full, 2.0);
    let by_id = verify_reachable_tree(&ak_full);

    let tree0 = app.current_a11y_tree().unwrap();
    let input_ak_id = accesskit::NodeId(tree0.id_for_key(&sk("todo/input")).unwrap().value());
    let toggle1_ak_id = accesskit::NodeId(
        tree0
            .id_for_key(&sk("todo/list/item:1/toggle"))
            .unwrap()
            .value(),
    );
    let toggle2_ak_id = accesskit::NodeId(
        tree0
            .id_for_key(&sk("todo/list/item:2/toggle"))
            .unwrap()
            .value(),
    );
    assert_eq!(by_id[&input_ak_id].author_id(), Some("todo/input"));
    assert_eq!(
        by_id[&toggle1_ak_id].author_id(),
        Some("todo/list/item:1/toggle")
    );
    assert_eq!(
        by_id[&toggle2_ak_id].author_id(),
        Some("todo/list/item:2/toggle")
    );

    // 1. Focus acquires human EditLease.
    assert!(WinitHost::dispatch_accesskit_action(
        &mut app,
        &accesskit::ActionRequest {
            action: accesskit::Action::Focus,
            target_tree: accesskit::TreeId::ROOT,
            target_node: input_ak_id,
            data: None,
        },
    ));
    assert_eq!(handle.snapshot().wait().active_leases.len(), 1);
    let _ = app.take_a11y_update(false);

    // 2. SetValue writes draft text into kernel surface input.
    assert!(WinitHost::dispatch_accesskit_action(
        &mut app,
        &accesskit::ActionRequest {
            action: accesskit::Action::SetValue,
            target_tree: accesskit::TreeId::ROOT,
            target_node: input_ak_id,
            data: Some(accesskit::ActionData::Value("默认 AccessKit 任务".into())),
        },
    ));
    let draft_delta = to_accesskit_update(&app.take_a11y_update(false).unwrap(), 2.0);
    assert!(draft_delta.tree.is_none());
    assert!(
        draft_delta
            .nodes
            .iter()
            .any(|(id, n)| *id == input_ak_id && n.value() == Some("默认 AccessKit 任务"))
    );

    // 3. Click on input commits `todo.add` into AgentKernel.
    assert!(WinitHost::dispatch_accesskit_action(
        &mut app,
        &accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: input_ak_id,
            data: None,
        },
    ));
    assert_eq!(sync.revision(), Revision::new(1));
    assert!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .nodes()
            .values()
            .any(|n| n.label.as_deref() == Some("默认 AccessKit 任务"))
    );
    let _ = app.take_a11y_update(false);

    // 4. Click on item 1 toggle updates checked state and keeps sibling item 2 NodeId stable.
    assert!(WinitHost::dispatch_accesskit_action(
        &mut app,
        &accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: toggle1_ak_id,
            data: None,
        },
    ));
    assert_eq!(sync.revision(), Revision::new(2));
    assert_eq!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .get_by_key(&sk("todo/list/item:1/toggle"))
            .unwrap()
            .state
            .checked,
        Some(true)
    );
    let toggle_delta = to_accesskit_update(&app.take_a11y_update(false).unwrap(), 2.0);
    assert!(toggle_delta.tree.is_none());
    assert!(
        toggle_delta
            .nodes
            .iter()
            .any(|(id, n)| *id == toggle1_ak_id && n.toggled() == Some(accesskit::Toggled::True))
    );
    assert_eq!(
        app.current_a11y_tree()
            .unwrap()
            .id_for_key(&sk("todo/list/item:2/toggle"))
            .map(|id| accesskit::NodeId(id.value())),
        Some(toggle2_ak_id),
        "sibling NodeId derived from SemanticKey must stay stable across mutations"
    );
}

fn cosmic_rich_spans() -> Vec<TextSpan> {
    vec![
        TextSpan::plain(" ◆ AI CO-PILOT ").bold().font_size(20.0),
        TextSpan::plain(" Human "),
        TextSpan::plain("42").bold().font_size(18.0),
        TextSpan::plain(" · Agent "),
        TextSpan::plain("17").bold().font_size(18.0),
        TextSpan::plain(" "),
        TextSpan::plain(" rev#1024-narrow-wrap ")
            .monospace()
            .bold()
            .font_size(16.0),
    ]
}

fn build_narrow_column(rich_key: &str, sibling_key: &str) -> WidgetNode {
    let rich = WidgetNode::rich_text(cosmic_rich_spans())
        .semantics(WidgetSemantics::new(sk(rich_key), SemanticRole::Paragraph))
        .with_style(Style {
            font_size: Some(12.0),
            ..Style::default()
        });
    let sibling = WidgetNode::container(vec![WidgetNode::text("Below")])
        .semantics(WidgetSemantics::new(sk(sibling_key), SemanticRole::Region))
        .with_style(Style {
            width: Some(180.0),
            height: Some(28.0),
            background_color: Some(Color::rgb(60, 90, 140)),
            ..Style::default()
        });
    WidgetNode::container(vec![rich, sibling]).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            gap: 8.0,
            ..FlexLayout::default()
        })),
        width: Some(190.0),
        ..Style::default()
    })
}

struct CosmicOverlayRichTextApp;

impl Component for CosmicOverlayRichTextApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            build_narrow_column("main/rich", "main/below"),
            WidgetNode::overlay(
                OverlaySpec::modal(),
                build_narrow_column("modal/rich", "modal/below"),
            ),
            WidgetNode::overlay(
                OverlaySpec::menu(Point::new(10.0, 10.0)),
                build_narrow_column("drawer/rich", "drawer/below"),
            ),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(260.0),
            height: Some(480.0),
            ..Style::default()
        })
    }
}

fn desktop_rect_of(app: &DesktopApp, key: &str) -> Rect<f32> {
    let tree = app.runtime().widget_tree().expect("widget tree");
    let mut stack = vec![tree.root_id()];
    let mut found: Option<WidgetId> = None;
    while let Some(id) = stack.pop() {
        let w = tree.get(id).unwrap();
        if w.semantics().is_some_and(|s| s.key.as_str() == key) {
            found = Some(id);
            break;
        }
        stack.extend_from_slice(w.children());
    }
    let id = found.unwrap_or_else(|| panic!("missing key `{key}`"));
    app.layout().geometry(id).unwrap().rect
}

#[test]
fn default_desktop_overlay_rich_text_matches_main_tree_under_cosmic_measurer() {
    let app = DesktopApp::new(CosmicOverlayRichTextApp, Size::new(260.0, 480.0), 2.0);

    let main_rich = desktop_rect_of(&app, "main/rich");
    let main_below = desktop_rect_of(&app, "main/below");
    let modal_rich = desktop_rect_of(&app, "modal/rich");
    let modal_below = desktop_rect_of(&app, "modal/below");
    let drawer_rich = desktop_rect_of(&app, "drawer/rich");
    let drawer_below = desktop_rect_of(&app, "drawer/below");

    // Must actually wrap onto multiple lines at 190px width.
    assert!(
        main_rich.height >= 40.0,
        "expected wrapped multi-span RichText height >= 40px, got {main_rich:?}"
    );
    assert!(
        (modal_rich.width - main_rich.width).abs() < 1e-3
            && (modal_rich.height - main_rich.height).abs() < 1e-3,
        "modal overlay RichText under CosmicTextMeasurer diverged from main tree: modal={modal_rich:?} main={main_rich:?}"
    );
    assert!(
        (drawer_rich.width - main_rich.width).abs() < 1e-3
            && (drawer_rich.height - main_rich.height).abs() < 1e-3,
        "drawer overlay RichText under CosmicTextMeasurer diverged from main tree: drawer={drawer_rich:?} main={main_rich:?}"
    );

    // Zero vertical overlap with following sibling in both overlays.
    assert!(((main_below.y - (main_rich.y + main_rich.height)) - 8.0).abs() < 1e-3);
    assert!(((modal_below.y - (modal_rich.y + modal_rich.height)) - 8.0).abs() < 1e-3);
    assert!(((drawer_below.y - (drawer_rich.y + drawer_rich.height)) - 8.0).abs() < 1e-3);

    let scene = app.build_scene().expect("scene");
    let rich_count = scene
        .draw_calls
        .iter()
        .filter(|dc| matches!(dc, DrawCall::RichText { .. }))
        .count();
    assert_eq!(rich_count, 3);
}
