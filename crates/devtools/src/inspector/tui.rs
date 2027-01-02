//! Ironside Inspector TUI built using `ironside-widget` (`Tabs` + `DataTable`) and
//! rendered via `ironside-render-terminal` (`TerminalApp` / `TerminalRenderer`).

use ironside_core::agent::ActionLogEntry;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_reactivity::{Signal, signal};
use ironside_render_terminal::{TerminalApp, TerminalColorMode};
use ironside_widget::{DataTable, TabItem, TableColumn, TableRowData, TableState, Tabs};

use crate::discovery::DiscoveryEntry;
use crate::trace::{TraceRecord, summarize_trace};

/// Data model displayed inside the four [`InspectorApp`] tabs.
#[derive(Debug, Clone, Default)]
pub struct InspectorViewData {
    pub apps: Vec<DiscoveryEntry>,
    pub trace_records: Vec<TraceRecord>,
    pub action_entries: Vec<ActionLogEntry>,
}

/// Interactive TUI Inspector root component powered by `ironside-widget` `Tabs` and `DataTable`.
pub struct InspectorApp {
    data: InspectorViewData,
    active_tab: Signal<String>,
    elements_table: Signal<TableState>,
    console_table: Signal<TableState>,
    perf_table: Signal<TableState>,
    actions_table: Signal<TableState>,
}

impl InspectorApp {
    /// Creates an inspector screen pre-populated with discovery, trace, and action-log data.
    pub fn new(data: InspectorViewData) -> Self {
        let elements_state = TableState::new(vec![
            TableColumn::new("pid", "PID", 40.0),
            TableColumn::new("app", "Application", 48.0),
            TableColumn::new("endpoint", "Endpoint", 64.0),
        ]);
        let console_state = TableState::new(vec![
            TableColumn::new("layer", "Layer", 40.0),
            TableColumn::new("kind", "Kind", 44.0),
            TableColumn::new("detail", "Target / Detail", 68.0),
        ]);
        let perf_state = TableState::new(vec![
            TableColumn::new("layer", "Layer", 44.0),
            TableColumn::new("events", "Events", 44.0),
            TableColumn::new("total_us", "Total (us)", 52.0),
        ]);
        let actions_state = TableState::new(vec![
            TableColumn::new("rev", "Revision", 40.0),
            TableColumn::new("actor", "Actor", 44.0),
            TableColumn::new("action", "Action", 64.0),
        ]);

        Self {
            data,
            active_tab: signal("elements".to_string()),
            elements_table: signal(elements_state),
            console_table: signal(console_state),
            perf_table: signal(perf_state),
            actions_table: signal(actions_state),
        }
    }

    /// Selects the initially active tab (`"elements"`, `"console"`, `"performance"`, `"actions"`).
    pub fn with_active_tab(self, tab_id: impl Into<String>) -> Self {
        self.active_tab.set(tab_id.into());
        self
    }

    fn build_elements_rows(&self) -> Vec<TableRowData> {
        if self.data.apps.is_empty() {
            return vec![TableRowData::new(
                "empty",
                vec![
                    "-".into(),
                    "No debug-mode apps discovered".into(),
                    "Start app with IRONSIDE_DEBUG=1".into(),
                ],
            )];
        }
        self.data
            .apps
            .iter()
            .map(|app| {
                TableRowData::new(
                    format!("app-{}", app.pid),
                    vec![
                        app.pid.to_string(),
                        app.app_name.clone(),
                        app.endpoint.clone(),
                    ],
                )
            })
            .collect()
    }

    fn build_console_rows(&self) -> Vec<TableRowData> {
        if self.data.trace_records.is_empty() {
            return vec![TableRowData::new(
                "empty",
                vec![
                    "-".into(),
                    "idle".into(),
                    "Pass --trace <file.ironside-trace>".into(),
                ],
            )];
        }
        self.data
            .trace_records
            .iter()
            .map(|rec| {
                TableRowData::new(
                    format!("ev-{}", rec.seq),
                    vec![
                        rec.layer.clone(),
                        rec.kind.clone(),
                        format!("{}: {}", rec.target, rec.detail),
                    ],
                )
            })
            .collect()
    }

    fn build_perf_rows(&self) -> Vec<TableRowData> {
        let summaries = summarize_trace(&self.data.trace_records);
        if summaries.is_empty() {
            return vec![TableRowData::new(
                "empty",
                vec!["-".into(), "0".into(), "0".into()],
            )];
        }
        summaries
            .into_iter()
            .map(|s| {
                TableRowData::new(
                    format!("perf-{}", s.layer),
                    vec![
                        s.layer,
                        s.event_count.to_string(),
                        s.total_duration_us.to_string(),
                    ],
                )
            })
            .collect()
    }

    fn build_actions_rows(&self) -> Vec<TableRowData> {
        if self.data.action_entries.is_empty() {
            return vec![TableRowData::new(
                "empty",
                vec![
                    "rev:0".into(),
                    "-".into(),
                    "Pass --action-log <actions.ndjson>".into(),
                ],
            )];
        }
        self.data
            .action_entries
            .iter()
            .map(|entry| {
                TableRowData::new(
                    format!("act-{}", entry.seq),
                    vec![
                        format!("{} -> {}", entry.revision_before, entry.revision_after),
                        entry.actor.id.clone(),
                        entry.action.clone(),
                    ],
                )
            })
            .collect()
    }
}

impl Component for InspectorApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let elements_rows = self.build_elements_rows();
        let elements_state = self.elements_table;

        let console_rows = self.build_console_rows();
        let console_state = self.console_table;

        let perf_rows = self.build_perf_rows();
        let perf_state = self.perf_table;

        let actions_rows = self.build_actions_rows();
        let actions_state = self.actions_table;

        let tabs = Tabs::new(
            vec![
                TabItem::new("elements", "Elements", move |_ctx| {
                    let mut table =
                        DataTable::new(elements_rows.clone(), elements_state, 20.0, 40.0);
                    if let Ok(key) = SemanticKey::new("inspector/elements-table") {
                        table = table.semantic_key(key);
                    }
                    WidgetNode::component(table)
                }),
                TabItem::new("console", "Console", move |_ctx| {
                    let mut table = DataTable::new(console_rows.clone(), console_state, 20.0, 40.0);
                    if let Ok(key) = SemanticKey::new("inspector/console-table") {
                        table = table.semantic_key(key);
                    }
                    WidgetNode::component(table)
                }),
                TabItem::new("performance", "Performance", move |_ctx| {
                    let mut table = DataTable::new(perf_rows.clone(), perf_state, 20.0, 40.0);
                    if let Ok(key) = SemanticKey::new("inspector/perf-table") {
                        table = table.semantic_key(key);
                    }
                    WidgetNode::component(table)
                }),
                TabItem::new("actions", "Actions", move |_ctx| {
                    let mut table = DataTable::new(actions_rows.clone(), actions_state, 20.0, 40.0);
                    if let Ok(key) = SemanticKey::new("inspector/actions-table") {
                        table = table.semantic_key(key);
                    }
                    WidgetNode::component(table)
                }),
            ],
            self.active_tab,
        );

        let tabs = match SemanticKey::new("inspector/tabs") {
            Ok(key) => tabs.semantic_key(key),
            Err(_) => tabs,
        };

        let header = WidgetNode::text(format!(
            "Ironside Inspector | Apps: {} | Trace Events: {} | Actions: {} | Tab: Left/Right",
            self.data.apps.len(),
            self.data.trace_records.len(),
            self.data.action_entries.len(),
        ))
        .with_style(Style {
            color: Some(Color::rgb(120, 210, 255)),
            height: Some(1.0),
            ..Style::empty()
        });

        WidgetNode::container(vec![header, WidgetNode::component(tabs)]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 1.0,
            })),
            ..Style::empty()
        })
    }
}

/// Renders a single headless frame of [`InspectorApp`] via [`TerminalApp`] / `TerminalRenderer`.
pub fn render_inspector_headless(
    data: InspectorViewData,
    active_tab: &str,
    cols: u16,
    rows: u16,
) -> String {
    let inspector = InspectorApp::new(data).with_active_tab(active_tab);
    let app = TerminalApp::new(inspector, cols, rows, TerminalColorMode::Ansi16);
    app.to_plain_text()
}
