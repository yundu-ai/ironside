//! Reactive state model for the official interactive `ironside-gallery` showcase (ADR-0038 §3).

use ironside_core::a11y::AccessibilityPreferences;
use ironside_core::geometry::Size;
use ironside_core::style::LayoutDirection;
use ironside_core::text::TextEditor;
use ironside_core::viewport::{InputModality, ViewportClass, ViewportEnvironment};
use ironside_reactivity::{Signal, signal};
use ironside_widget::{
    DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, SelectionMode, SelectionModel,
    StreamingMarkdownState, ThemeMode,
};

/// Top-level section tabs in `ironside-gallery`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GallerySection {
    Overview,
    FormsAndInputs,
    DataAndDock,
    StreamingAndCharts,
    AccessibilityInspector,
}

impl GallerySection {
    pub const ALL: &'static [Self] = &[
        Self::Overview,
        Self::FormsAndInputs,
        Self::DataAndDock,
        Self::StreamingAndCharts,
        Self::AccessibilityInspector,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::FormsAndInputs => "forms",
            Self::DataAndDock => "data",
            Self::StreamingAndCharts => "streaming",
            Self::AccessibilityInspector => "a11y",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::FormsAndInputs => "Forms & Code",
            Self::DataAndDock => "Data & Dock",
            Self::StreamingAndCharts => "AI & Charts",
            Self::AccessibilityInspector => "A11y & Tree",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "forms" => Self::FormsAndInputs,
            "data" => Self::DataAndDock,
            "streaming" => Self::StreamingAndCharts,
            "a11y" => Self::AccessibilityInspector,
            _ => Self::Overview,
        }
    }
}

/// Complete reactive state shared across all interactive gallery pages and live toggles.
#[derive(Clone)]
pub struct GalleryState {
    pub active_section: Signal<String>,
    pub dark_mode: Signal<bool>,
    pub rtl_mode: Signal<bool>,
    pub font_scale: Signal<f32>,
    pub high_contrast: Signal<bool>,
    pub reduced_motion: Signal<bool>,
    pub simulated_class: Signal<ViewportClass>,
    pub touch_modality: Signal<bool>,
    pub sheet_open: Signal<bool>,
    pub switch_on: Signal<bool>,
    pub slider_val: Signal<f32>,
    pub text_editor: Signal<TextEditor>,
    pub code_editor: Signal<TextEditor>,
    pub table_scroll_x: Signal<f32>,
    pub table_scroll_y: Signal<f32>,
    pub selection: Signal<SelectionModel>,
    pub dock: Signal<DockLayoutState>,
    pub markdown: Signal<StreamingMarkdownState>,
    pub last_copied_code: Signal<String>,
    pub inline_approved: Signal<bool>,
    pub inspector_enabled: Signal<bool>,
}

impl Default for GalleryState {
    fn default() -> Self {
        Self::new()
    }
}

impl GalleryState {
    pub fn new() -> Self {
        let mut ed = TextEditor::new();
        ed.insert("Ironside glyph-accurate input");
        let mut code = TextEditor::new();
        code.insert("fn main() {\n    println!(\"Pure-native six-platform UI\");\n}");

        let dock = DockLayoutState::new(DockNode::split(
            "gallery_split",
            DockSplitAxis::Horizontal,
            0.35,
            DockNode::tabs(
                "left",
                vec![
                    DockPanelSpec::new("outline", "Outline"),
                    DockPanelSpec::new("tokens", "Tokens"),
                ],
            ),
            DockNode::tabs(
                "center",
                vec![
                    DockPanelSpec::new("canvas", "Canvas"),
                    DockPanelSpec::new("console", "Console"),
                ],
            ),
        ));

        let mut md = StreamingMarkdownState::new();
        md.push_chunk("## Streaming Agent Response\n\n");
        md.push_chunk("| Backend | Mode |\n| --- | --- |\n| Metal/Vulkan/DX12 | GPU |\n| tiny-skia | CPU Fallback |\n\n");
        md.push_chunk("- [x] Zero WebView / Zero DOM\n- [x] WCAG 2.2 AA Audited\n\n");
        md.push_chunk("```rust\nlet ready = true;\n```\n");
        md.push_chunk("[[slot:gallery_approval]]\n");
        md.finish();

        Self {
            active_section: signal(GallerySection::Overview.id().to_string()),
            dark_mode: signal(true),
            rtl_mode: signal(false),
            font_scale: signal(1.0),
            high_contrast: signal(false),
            reduced_motion: signal(false),
            simulated_class: signal(ViewportClass::Expanded),
            touch_modality: signal(false),
            sheet_open: signal(false),
            switch_on: signal(true),
            slider_val: signal(65.0),
            text_editor: signal(ed),
            code_editor: signal(code),
            table_scroll_x: signal(0.0),
            table_scroll_y: signal(0.0),
            selection: signal(SelectionModel::new(SelectionMode::Multi)),
            dock: signal(dock),
            markdown: signal(md),
            last_copied_code: signal(String::new()),
            inline_approved: signal(false),
            inspector_enabled: signal(false),
        }
    }

    pub fn theme_mode(&self) -> ThemeMode {
        if self.dark_mode.get() {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        }
    }

    pub fn layout_direction(&self) -> LayoutDirection {
        if self.rtl_mode.get() {
            LayoutDirection::Rtl
        } else {
            LayoutDirection::Ltr
        }
    }

    pub fn accessibility_preferences(&self) -> AccessibilityPreferences {
        AccessibilityPreferences {
            font_scale: self.font_scale.get(),
            high_contrast: self.high_contrast.get(),
            forced_colors: None,
            reduced_motion: self.reduced_motion.get(),
            reduced_transparency: self.high_contrast.get(),
            screen_reader_active: true,
        }
    }

    pub fn viewport_environment(&self) -> ViewportEnvironment {
        let width = match self.simulated_class.get() {
            ViewportClass::Compact => 390.0,
            ViewportClass::Medium => 720.0,
            ViewportClass::Expanded => 1024.0,
            ViewportClass::Large => 1440.0,
        };
        let modality = if self.touch_modality.get() {
            InputModality::Touch
        } else {
            InputModality::Pointer
        };
        ViewportEnvironment::from_size(Size::new(width, 760.0), modality)
    }
}
