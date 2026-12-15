use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Size;
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::style::{Color, Style};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_ui::{
    CellBuffer, DesktopApp, GpuRenderer, KernelSurface, Key, KeyModifiers, PointerButton,
    SemanticRenderMetrics, TerminalApp, TerminalColorMode, TerminalInput, ViewOverrideRegistry,
};
use serde_json::{Value, json};

struct DemoBoard {
    items: Vec<(u64, String)>,
    next_id: u64,
}

impl DemoBoard {
    fn sample() -> Self {
        Self {
            items: vec![(1, "首条任务".into())],
            next_id: 2,
        }
    }
}

impl KernelApp for DemoBoard {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("demo.board", "Demo Board", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "board.add",
                "Add Item",
                "Add a board item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "title": { "type": "string", "minLength": 1 } },
                    "required": ["title"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "board.remove",
                "Remove Item",
                "Delete an item permanently",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "board.add" => {
                let title = request.params["title"].as_str().unwrap().to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, title.clone()));
                Ok(json!({ "id": id, "title": title }))
            }
            "board.remove" => {
                let id = request.params["id"].as_u64().unwrap();
                self.items.retain(|(i, _)| *i != id);
                Ok(json!({ "removed": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("demo")?, SemanticRole::Document)
                .with_label("Demo"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("demo/heading")?, SemanticRole::Heading)
                .with_label("语义默认映射演示"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("demo/input")?, SemanticRole::TextInput)
                .with_label("输入任务")
                .with_action(
                    ActionBinding::new("board.add").with_default_params(json!({ "title": "" })),
                ),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("demo/list")?, SemanticRole::List),
        )?;
        for (id, title) in &self.items {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("demo/list/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone()),
            )?;
        }
        b.build()
    }
}

fn spawn_board() -> KernelHandle {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("board.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("board.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    let kernel = AgentKernel::mount_with_config(
        DemoBoard::sample(),
        KernelConfig::default()
            .with_policy(policy)
            .with_human_attached(true),
    )
    .expect("mount");
    KernelHandle::spawn(kernel)
}

fn find_text_cell(buffer: &CellBuffer, needle: &str) -> Option<(u16, u16)> {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() {
        return None;
    }
    for row in 0..buffer.height() {
        let mut cells: Vec<(usize, char)> = Vec::new();
        for col in 0..buffer.width() {
            let cell = buffer.get(col, row)?;
            if !cell.continuation {
                cells.push((col, cell.ch));
            }
        }
        for window in cells.windows(needle_chars.len()) {
            if window
                .iter()
                .zip(needle_chars.iter())
                .all(|((_, ch), expected)| ch == expected)
            {
                return Some((window[0].0 as u16, row as u16));
            }
        }
    }
    None
}

#[test]
fn semantic_surface_renders_overrides_manages_leases_and_approves_across_terminal_and_gpu() {
    let handle = spawn_board();

    // Register a SemanticKey view override for the heading
    let mut overrides = ViewOverrideRegistry::new();
    overrides.register(SemanticKey::new("demo/heading").unwrap(), |node, ctx| {
        WidgetNode::text(format!(
            "★ 定制视图: {}",
            node.label.as_deref().unwrap_or("")
        ))
        .with_style(Style {
            color: Some(Color::rgb(255, 220, 80)),
            font_size: Some(ctx.metrics().title_font_size),
            height: Some(ctx.metrics().row_height),
            ..Style::empty()
        })
    });

    // Attach Terminal surface + wakeup counter
    let (term_surface, term_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("alice").with_session("term"),
        SemanticRenderMetrics::terminal(),
        overrides.clone(),
    );
    let term_wakes = Arc::new(AtomicUsize::new(0));
    let term_wakes_ref = Arc::clone(&term_wakes);
    let _term_sub = term_sync.bind_wakeup(move |_| {
        term_wakes_ref.fetch_add(1, Ordering::SeqCst);
    });
    let mut term = TerminalApp::new(term_surface, 80, 20, TerminalColorMode::TrueColor);

    // Verify custom override + default mapped list item appear in CellBuffer
    let initial_plain = term.renderer().buffer().to_plain_text();
    assert!(initial_plain.contains("定制视图: 语义默认映射演示"));
    assert!(initial_plain.contains("首条任务"));

    // Focus TextInput -> acquires EditLease automatically
    term.focus_next();
    let active_leases = handle.snapshot().wait().active_leases;
    assert_eq!(active_leases.len(), 1);
    assert_eq!(
        active_leases[0].target,
        SemanticKey::new("demo/input").unwrap()
    );

    // Agent attempting to write to leased demo/input is blocked
    let blocked = handle
        .dispatch(
            ActionRequest::new(
                Actor::agent("bot-1"),
                "board.add",
                json!({ "title": "Blocked" }),
            )
            .with_target(SemanticKey::new("demo/input").unwrap()),
        )
        .wait();
    assert!(matches!(blocked, Err(ActionError::LeaseConflict { .. })));

    // Human types & presses Enter in terminal -> submits board.add Action
    for ch in ["新", "增"] {
        term.handle_input(TerminalInput::Key {
            key: Key::Character(ch.into()),
            modifiers: KeyModifiers::default(),
        });
    }
    term.handle_input(TerminalInput::Key {
        key: Key::Enter,
        modifiers: KeyModifiers::default(),
    });
    assert!(term.renderer().buffer().to_plain_text().contains("新增"));
    assert_eq!(handle.snapshot().wait().revision, Revision::new(1));

    // Attach Desktop GPU surface (offline headless pixel seam) to the exact same kernel
    let (gpu_surface, gpu_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("alice").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        overrides,
    );
    let gpu_wakes = Arc::new(AtomicUsize::new(0));
    let gpu_wakes_ref = Arc::clone(&gpu_wakes);
    let _gpu_sub = gpu_sync.bind_wakeup(move |_| {
        gpu_wakes_ref.fetch_add(1, Ordering::SeqCst);
    });
    let logical = Size::new(640.0, 420.0);
    let mut desktop = DesktopApp::new(gpu_surface, logical, 1.0);
    let mut gpu_renderer = GpuRenderer::new_headless().expect("headless GPU renderer initializes");
    let frame_before = gpu_renderer
        .render_to_rgba(
            &desktop.take_scene_if_needed().expect("initial GPU scene"),
            logical,
            1.0,
        )
        .expect("headless frame before");

    // External Agent triggers high-risk destructive remove -> suspends as Approval + wakes both surfaces
    let outcome = handle
        .dispatch(
            ActionRequest::new(Actor::agent("bot-1"), "board.remove", json!({ "id": 1 }))
                .with_target(SemanticKey::new("demo/list/item:1").unwrap()),
        )
        .wait()
        .expect("approval pending");
    assert!(matches!(outcome, DispatchOutcome::PendingApproval(_)));
    assert!(term_wakes.load(Ordering::SeqCst) >= 1);
    assert!(gpu_wakes.load(Ordering::SeqCst) >= 1);

    // Sync both surfaces -> Approval panel renders in Terminal & alters GPU pixels
    assert!(term_sync.sync_if_dirty());
    assert!(term.flush_frame());
    let plain_with_approval = term.renderer().buffer().to_plain_text();
    assert!(plain_with_approval.contains("待人工审批"));
    assert!(plain_with_approval.contains("[批准]"));

    assert!(gpu_sync.sync_if_dirty());
    assert!(desktop.flush_external_updates());
    let frame_with_approval = gpu_renderer
        .render_to_rgba(
            &desktop
                .take_scene_if_needed()
                .expect("GPU redraw after approval wakeup"),
            logical,
            1.0,
        )
        .expect("headless frame with approval");
    assert_ne!(frame_before.pixels, frame_with_approval.pixels);

    // Human clicks [批准] button in Terminal CellBuffer -> executes destructive removal & syncs all surfaces
    let (approve_col, approve_row) =
        find_text_cell(term.renderer().buffer(), "[批准]").expect("locate approve button");
    term.handle_input(TerminalInput::Click {
        col: approve_col + 1,
        row: approve_row,
        button: PointerButton::Left,
    });

    assert_eq!(handle.snapshot().wait().revision, Revision::new(2));
    let plain_after = term.renderer().buffer().to_plain_text();
    assert!(!plain_after.contains("首条任务"));
    assert!(!plain_after.contains("待人工审批"));

    assert!(gpu_sync.sync_if_dirty());
    assert!(desktop.flush_external_updates());
    let frame_after = gpu_renderer
        .render_to_rgba(
            &desktop
                .take_scene_if_needed()
                .expect("GPU redraw after approval execution"),
            logical,
            1.0,
        )
        .expect("headless frame after approval");
    assert_ne!(frame_with_approval.pixels, frame_after.pixels);
}
