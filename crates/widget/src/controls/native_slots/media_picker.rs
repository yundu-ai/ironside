//! Cross-platform media/photo picker trigger with `.native()` OS sheet binding
//! (`PHPickerViewController` / `UIImagePickerController` / `NSOpenPanel`).

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::native_island::is_forbidden_webview_factory_kind;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Style;

use crate::controls::Button;

/// Canonical `MobileIslandSpec::factory_kind` for OS media picker presentation.
pub const MEDIA_PICKER_FACTORY_KIND: &str = "media_picker";

/// Supported media filters for [`MediaPicker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaKind {
    #[default]
    Images,
    CameraOrPhotos,
    AnyFile,
}

impl MediaKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Images => "images",
            Self::CameraOrPhotos => "camera_or_photos",
            Self::AnyFile => "any_file",
        }
    }
}

/// Button/trigger opening the OS native photo/camera/file picker when `.native()` is enabled.
pub struct MediaPicker {
    label: String,
    kind: MediaKind,
    use_native: bool,
    semantic_key: Option<SemanticKey>,
    on_trigger: Option<Rc<dyn Fn()>>,
}

impl MediaPicker {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            kind: MediaKind::Images,
            use_native: false,
            semantic_key: None,
            on_trigger: None,
        }
    }

    pub fn accept(mut self, kind: MediaKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn on_trigger(mut self, cb: impl Fn() + 'static) -> Self {
        self.on_trigger = Some(Rc::new(cb));
        self
    }

    /// Opts into OS-native photo/camera/file picker presentation via `Native View Island`.
    pub fn native(mut self) -> Self {
        debug_assert!(!is_forbidden_webview_factory_kind(
            MEDIA_PICKER_FACTORY_KIND
        ));
        self.use_native = true;
        self
    }

    pub const fn is_native(&self) -> bool {
        self.use_native
    }
}

impl Component for MediaPicker {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let key = self
            .semantic_key
            .clone()
            .unwrap_or_else(|| SemanticKey::new("native/media_picker").expect("valid key"));
        let mut semantics =
            WidgetSemantics::new(key, SemanticRole::Button).with_label(self.label.clone());
        if self.use_native {
            semantics = semantics.with_value(format!(
                "island={MEDIA_PICKER_FACTORY_KIND};accept={}",
                self.kind.as_str()
            ));
        }

        let mut btn = Button::new(self.label.clone());
        if let Some(cb) = self.on_trigger.clone() {
            btn = btn.on_click(move || cb());
        }

        WidgetNode::container(vec![WidgetNode::component(btn)])
            .semantics(semantics)
            .with_style(Style::empty())
    }
}
