use crate::native_control::NativeControlDescriptor;
use crate::semantic::{ActionBinding, SemanticKey, SemanticRole, SemanticState};

/// Optional semantic annotation attached to a [`super::WidgetNode`] so pure-component UIs
/// can be projected into a [`crate::semantic::SemanticTree`] for AI Agents and a11y (ADR-0015 §4).
#[derive(Debug, Clone, PartialEq)]
pub struct WidgetSemantics {
    pub role: SemanticRole,
    pub key: SemanticKey,
    pub label: Option<String>,
    pub value: Option<String>,
    pub state: SemanticState,
    pub actions: Vec<ActionBinding>,
    /// Present when the widget explicitly opted into OS-native rendering via `.native()` (ADR-0041).
    pub native_control: Option<NativeControlDescriptor>,
}

impl WidgetSemantics {
    pub fn new(key: SemanticKey, role: SemanticRole) -> Self {
        Self {
            role,
            key,
            label: None,
            value: None,
            state: SemanticState::default(),
            actions: Vec::new(),
            native_control: None,
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn with_state(mut self, state: SemanticState) -> Self {
        self.state = state;
        self
    }

    pub fn with_action(mut self, binding: ActionBinding) -> Self {
        self.actions.push(binding);
        self
    }

    pub fn with_native_control(mut self, descriptor: NativeControlDescriptor) -> Self {
        self.native_control = Some(descriptor);
        self
    }
}
