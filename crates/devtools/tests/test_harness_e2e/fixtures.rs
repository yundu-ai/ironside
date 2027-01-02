use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, ActorSelector, CapabilityPolicy,
    CapabilityRule,
};
use ironside_core::component::{
    BuildContext, Clipboard, Component, Event, EventPropagation, GestureKind, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_core::text::TextEditor;
use ironside_engine::runtime::MemoryClipboard;
use ironside_kernel::{KernelApp, KernelAppMetadata, KernelConfig};
use ironside_reactivity::{Signal, signal};
use ironside_widget::{Button, Checkbox, TextInput};
use serde_json::{Value, json};

static TEMP_TRACE_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn temp_trace_path(name: &str) -> PathBuf {
    let seq = TEMP_TRACE_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("ironside-harness-e2e-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp trace dir");
    dir.join(format!("{name}.json"))
}

// ===========================================================================
// Fixture 1: Rich interactive pure-Component app (TextInput + Button + Checkbox
//            + scrollable list + double-click / drag / pinch canvas)
// ===========================================================================

#[derive(Clone, Default)]
pub struct PlaygroundTelemetry {
    pub double_clicks: usize,
    pub drag_moves: usize,
    pub drag_completed: bool,
    pub last_pinch_scale: Option<f32>,
    pub button_clicks: usize,
}

#[derive(Clone)]
pub struct PlaygroundState {
    pub editor: Signal<TextEditor>,
    pub checked: Signal<bool>,
    pub submitted: Signal<String>,
    pub clipboard: Arc<MemoryClipboard>,
    pub telemetry: Rc<RefCell<PlaygroundTelemetry>>,
}

impl PlaygroundState {
    pub fn new(clipboard: Arc<MemoryClipboard>) -> Self {
        Self {
            editor: signal(TextEditor::new()),
            checked: signal(false),
            submitted: signal(String::new()),
            clipboard,
            telemetry: Rc::new(RefCell::new(PlaygroundTelemetry::default())),
        }
    }
}

struct InteractiveCanvas {
    telemetry: Rc<RefCell<PlaygroundTelemetry>>,
}

impl Component for InteractiveCanvas {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let tel = Rc::clone(&self.telemetry);
        ctx.on_event(move |event| match event {
            Event::Pointer(p) => match p.kind {
                PointerEventKind::Down if p.click_count >= 2 => {
                    tel.borrow_mut().double_clicks += 1;
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    tel.borrow_mut().drag_moves += 1;
                    EventPropagation::Stop
                }
                PointerEventKind::Up => {
                    let mut t = tel.borrow_mut();
                    if t.drag_moves > 0 {
                        t.drag_completed = true;
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            Event::Gesture(g) => {
                if let GestureKind::Pinch { scale, .. } = g.kind {
                    tel.borrow_mut().last_pinch_scale = Some(scale);
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            }
            _ => EventPropagation::Continue,
        });

        WidgetNode::container(vec![WidgetNode::text("Interactive Canvas")])
            .with_style(Style {
                width: Some(260.0),
                height: Some(80.0),
                background_color: Some(Color::rgb(32, 48, 72)),
                border: Some(Border {
                    width: 1.0,
                    color: Color::rgb(90, 140, 210),
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })
            .semantics(
                WidgetSemantics::new(
                    SemanticKey::new("play/canvas").expect("valid key"),
                    SemanticRole::Region,
                )
                .with_label("Canvas"),
            )
    }
}

pub struct PlaygroundApp {
    pub state: PlaygroundState,
}

impl Component for PlaygroundApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let submitted_text = self.state.submitted.get();
        let checked_val = self.state.checked.get();
        let editor_for_submit = self.state.editor;
        let submitted_for_btn = self.state.submitted;
        let tel_for_btn = Rc::clone(&self.state.telemetry);

        let input = TextInput::new(self.state.editor)
            .semantic_key(SemanticKey::new("play/input").expect("valid key"))
            .label("Search Query")
            .placeholder("Type here...")
            .width(260.0)
            .clipboard(Arc::clone(&self.state.clipboard) as Arc<dyn Clipboard>);

        let submit_btn = Button::new("Submit")
            .semantic_key(SemanticKey::new("play/submit").expect("valid key"))
            .on_click(move || {
                tel_for_btn.borrow_mut().button_clicks += 1;
                let text = editor_for_submit.with(|e| e.text.clone());
                submitted_for_btn.set(text);
            });

        let agree_cb = Checkbox::new("Accept Terms", self.state.checked);

        let scroll_items: Vec<WidgetNode> = (0..12)
            .map(|i| {
                WidgetNode::container(vec![WidgetNode::text(format!("Row #{i}"))])
                    .with_style(Style {
                        height: Some(36.0),
                        background_color: Some(Color::rgb(28, 32, 40)),
                        ..Style::empty()
                    })
                    .semantics(
                        WidgetSemantics::new(
                            SemanticKey::new(format!("play/row/{i}")).expect("valid key"),
                            SemanticRole::ListItem,
                        )
                        .with_label(format!("Row #{i}")),
                    )
            })
            .collect();

        let scroll_list = WidgetNode::container(scroll_items)
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 4.0,
                    ..FlexLayout::default()
                })),
                width: Some(260.0),
                height: Some(120.0),
                overflow: Some(Overflow::Scroll),
                background_color: Some(Color::rgb(18, 22, 28)),
                ..Style::empty()
            })
            .semantics(
                WidgetSemantics::new(
                    SemanticKey::new("play/list").expect("valid key"),
                    SemanticRole::List,
                )
                .with_label("Item List"),
            );

        let status = WidgetNode::text(format!(
            "Submitted: {submitted_text} | Checked: {checked_val}"
        ))
        .semantics(
            WidgetSemantics::new(
                SemanticKey::new("play/status").expect("valid key"),
                SemanticRole::Status,
            )
            .with_label("Status")
            .with_value(format!("{submitted_text}|{checked_val}")),
        );

        WidgetNode::container(vec![
            WidgetNode::component(input),
            WidgetNode::component(submit_btn),
            WidgetNode::component(agree_cb),
            WidgetNode::component(InteractiveCanvas {
                telemetry: Rc::clone(&self.state.telemetry),
            }),
            scroll_list,
            status,
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            padding: Some(Insets::all(12.0)),
            background_color: Some(Color::rgb(14, 17, 23)),
            ..Style::empty()
        })
    }
}

// ===========================================================================
// Fixture 4: Headless KernelApp with Approval + EditLease + ActionLog + A11y
// ===========================================================================

#[derive(Default)]
pub struct TaskKernelApp {
    tasks: Vec<String>,
}

impl KernelApp for TaskKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("task-board", "Task Board", "1.0.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "task.add",
                "Add Task",
                "Appends a new task item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "text": { "type": "string" } },
                    "required": ["text"]
                }),
            ),
            ActionDescriptor::new(
                "task.purge_all",
                "Purge All Tasks",
                "Destructively deletes all tasks (requires approval)",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "task.add" => {
                let text = request
                    .params
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "non-empty `text` required".into(),
                    })?;
                self.tasks.push(text.to_string());
                Ok(json!({ "count": self.tasks.len() }))
            }
            "task.purge_all" => {
                let removed = self.tasks.len();
                self.tasks.clear();
                Ok(json!({ "removed": removed }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut builder = SemanticTreeBuilder::new();
        let root = builder.set_root(
            SemanticNodeDraft::new(SemanticKey::new("tasks/root")?, SemanticRole::Document)
                .with_label("Task Board"),
        )?;
        builder.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("tasks/input")?, SemanticRole::TextInput)
                .with_label("New Task")
                .with_action(
                    ActionBinding::new("task.add")
                        .with_trigger("submit")
                        .with_default_params(json!({ "text": "" })),
                ),
        )?;
        builder.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("tasks/purge_btn")?, SemanticRole::Button)
                .with_label("Purge All")
                .with_action(ActionBinding::new("task.purge_all").with_trigger("press")),
        )?;
        builder.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("tasks/count")?, SemanticRole::Status)
                .with_label("Task Count")
                .with_value(self.tasks.len().to_string()),
        )?;
        let list = builder.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("tasks/list")?, SemanticRole::List)
                .with_label("Tasks"),
        )?;
        for (idx, task) in self.tasks.iter().enumerate() {
            builder.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("tasks/item/{idx}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(task.clone())
                .with_value(task.clone()),
            )?;
        }
        builder.build()
    }
}

pub fn kernel_config_with_destructive_approval() -> KernelConfig {
    let policy = CapabilityPolicy::default()
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Any)
                .with_action_pattern("task.purge_all"),
        )
        .with_rule(CapabilityRule::allow(ActorSelector::Any));
    KernelConfig {
        policy,
        ..KernelConfig::default()
    }
}
