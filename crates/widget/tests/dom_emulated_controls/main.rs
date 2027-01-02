use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, Revision,
};
use ironside_core::component::{Key, Modifiers, WidgetNode};
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{
    ActionBinding, LiveRegionPoliteness, SemanticKey, SemanticNodeDraft, SemanticRole,
    SemanticTree, SemanticTreeBuilder, SemanticTreeError,
};
use ironside_core::style::Color;
use ironside_core::text::TextEditor;
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelHandle};
use ironside_reactivity::Signal;
use ironside_widget::{
    Breadcrumb, BreadcrumbItem, Button, CodeLanguage, CodeView, ColorPicker, CommandItem,
    CommandPalette, DEFAULT_COLOR_PALETTE, DatePicker, Drawer, DrawerSide, FormField,
    FormFieldState, FormState, KernelSurface, MarkdownBlock, MarkdownView, Pagination,
    SemanticRenderMetrics, SimpleDate, StatusBar, ThemeMode, ThemeTokens, Toolbar, UiTestHarness,
    ValidationRule, ViewOverrideRegistry, highlight_code_line, parse_inline_spans,
    parse_markdown_blocks, set_theme_mode,
};
use serde_json::{Value, json};

mod part_1;
mod part_2;
mod part_3;

struct StepperSurfaceApp {
    volume: i32,
    threads: i32,
}

impl KernelApp for StepperSurfaceApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("test.stepper", "Stepper", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        let obj = json!({ "type": "object" });
        vec![
            ActionDescriptor::new(
                "vol.dec",
                "Vol -",
                "Decrease volume",
                ActionRisk::Write,
                obj.clone(),
            ),
            ActionDescriptor::new(
                "vol.inc",
                "Vol +",
                "Increase volume",
                ActionRisk::Write,
                obj.clone(),
            ),
            ActionDescriptor::new(
                "threads.set",
                "Set threads",
                "Set count",
                ActionRisk::Write,
                obj,
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "vol.dec" => {
                self.volume -= 5;
                Ok(json!({ "volume": self.volume }))
            }
            "vol.inc" => {
                self.volume += 5;
                Ok(json!({ "volume": self.volume }))
            }
            "threads.set" => {
                if let Some(v) = request.params.get("value").and_then(Value::as_f64) {
                    self.threads = v.round() as i32;
                }
                Ok(json!({ "threads": self.threads }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(SemanticNodeDraft::new(
            SemanticKey::new("app")?,
            SemanticRole::Document,
        ))?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/volume")?, SemanticRole::Slider)
                .with_label("Volume")
                .with_value(format!("{}%", self.volume))
                .with_action(ActionBinding::new("vol.dec").with_trigger("decrement"))
                .with_action(ActionBinding::new("vol.inc").with_trigger("increment")),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/threads")?, SemanticRole::SpinButton)
                .with_label("Threads")
                .with_value(format!("{}", self.threads))
                .with_action(
                    ActionBinding::new("threads.set")
                        .with_trigger("change")
                        .with_default_params(json!({ "value": self.threads })),
                ),
        )?;
        b.build()
    }
}
