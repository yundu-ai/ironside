//! Form validation state and [`FormField`] wrapper control.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::{LiveRegionPoliteness, SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode, Style};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type CustomValidator = Rc<dyn Fn(&str) -> Result<(), String>>;
type ChildBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;

/// Declarative validation rule evaluated against a [`FormFieldState`] value.
#[derive(Clone)]
pub enum ValidationRule {
    Required,
    MinLength(usize),
    MaxLength(usize),
    Contains(String),
    Custom(CustomValidator),
}

impl fmt::Debug for ValidationRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Required => write!(f, "ValidationRule::Required"),
            Self::MinLength(n) => f.debug_tuple("ValidationRule::MinLength").field(n).finish(),
            Self::MaxLength(n) => f.debug_tuple("ValidationRule::MaxLength").field(n).finish(),
            Self::Contains(s) => f.debug_tuple("ValidationRule::Contains").field(s).finish(),
            Self::Custom(_) => write!(f, "ValidationRule::Custom(..)"),
        }
    }
}

impl ValidationRule {
    /// Creates a [`ValidationRule::Custom`] validator from a closure.
    pub fn custom(f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        Self::Custom(Rc::new(f))
    }

    /// Evaluates this rule against `value`, returning `Ok(())` or a user-facing error message.
    pub fn check(&self, value: &str) -> Result<(), String> {
        match self {
            Self::Required => {
                if value.trim().is_empty() {
                    Err("This field is required".into())
                } else {
                    Ok(())
                }
            }
            Self::MinLength(min) => {
                if value.chars().count() < *min {
                    Err(format!("Must be at least {min} characters"))
                } else {
                    Ok(())
                }
            }
            Self::MaxLength(max) => {
                if value.chars().count() > *max {
                    Err(format!("Must be at most {max} characters"))
                } else {
                    Ok(())
                }
            }
            Self::Contains(needle) => {
                if value.contains(needle.as_str()) {
                    Ok(())
                } else {
                    Err(format!("Must contain \"{needle}\""))
                }
            }
            Self::Custom(validator) => validator(value),
        }
    }
}

/// Reactive state container for a single form field (`value`, `touched`, `error`).
#[derive(Clone)]
pub struct FormFieldState {
    pub value: Signal<String>,
    pub touched: Signal<bool>,
    pub error: Signal<Option<String>>,
    initial_value: String,
    rules: Rc<RefCell<Vec<ValidationRule>>>,
}

impl FormFieldState {
    pub fn new(initial: impl Into<String>) -> Self {
        Self::with_rules(initial, Vec::new())
    }

    pub fn with_rules(initial: impl Into<String>, rules: Vec<ValidationRule>) -> Self {
        let initial_value = initial.into();
        Self {
            value: Signal::new(initial_value.clone()),
            touched: Signal::new(false),
            error: Signal::new(None),
            initial_value,
            rules: Rc::new(RefCell::new(rules)),
        }
    }

    /// Replaces the stored default validation rules for this field.
    pub fn set_rules(&self, rules: Vec<ValidationRule>) {
        *self.rules.borrow_mut() = rules;
    }

    /// Updates `value`, marks the field touched, and re-validates stored rules if any.
    pub fn set_value(&self, next: impl Into<String>) {
        self.value.set(next.into());
        self.touched.set(true);
        let rules = self.rules.borrow().clone();
        if !rules.is_empty() {
            let _ = self.validate(&rules);
        }
    }

    /// Validates `self.value` against `rules`, updating `self.error` and `self.touched`.
    pub fn validate(&self, rules: &[ValidationRule]) -> bool {
        let current = self.value.get();
        self.touched.set(true);
        for rule in rules {
            if let Err(msg) = rule.check(&current) {
                self.error.set(Some(msg));
                return false;
            }
        }
        self.error.set(None);
        true
    }

    /// Validates `self.value` against the rules stored on this [`FormFieldState`].
    pub fn validate_stored(&self) -> bool {
        let rules = self.rules.borrow().clone();
        self.validate(&rules)
    }

    /// Returns `true` when there is no active error and all stored rules currently pass.
    pub fn is_valid(&self) -> bool {
        if self.error.get().is_some() {
            return false;
        }
        let current = self.value.get();
        self.rules
            .borrow()
            .iter()
            .all(|rule| rule.check(&current).is_ok())
    }

    /// Resets `value` back to its initial value and clears `touched` and `error`.
    pub fn reset(&self) {
        self.value.set(self.initial_value.clone());
        self.touched.set(false);
        self.error.set(None);
    }
}

/// Collection of named [`FormFieldState`] instances with aggregate validation and reset.
#[derive(Clone, Default)]
pub struct FormState {
    fields: Rc<RefCell<BTreeMap<String, FormFieldState>>>,
}

impl FormState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an existing [`FormFieldState`] under `name` and returns a clone.
    pub fn register(&self, name: impl Into<String>, state: FormFieldState) -> FormFieldState {
        self.fields.borrow_mut().insert(name.into(), state.clone());
        state
    }

    /// Creates, registers, and returns a new [`FormFieldState`] with `initial` and `rules`.
    pub fn add_field(
        &self,
        name: impl Into<String>,
        initial: impl Into<String>,
        rules: Vec<ValidationRule>,
    ) -> FormFieldState {
        let field = FormFieldState::with_rules(initial, rules);
        self.register(name, field)
    }

    /// Looks up a registered field by `name`.
    pub fn field(&self, name: &str) -> Option<FormFieldState> {
        self.fields.borrow().get(name).cloned()
    }

    /// Validates every registered field (without short-circuiting) and returns `true` iff all pass.
    pub fn validate_all(&self) -> bool {
        let snapshot: Vec<FormFieldState> = self.fields.borrow().values().cloned().collect();
        let mut all_valid = true;
        for field in snapshot {
            if !field.validate_stored() {
                all_valid = false;
            }
        }
        all_valid
    }

    /// Returns `true` iff every registered field is currently valid.
    pub fn is_valid(&self) -> bool {
        self.fields.borrow().values().all(FormFieldState::is_valid)
    }

    /// Resets every registered field back to its initial pristine state.
    pub fn reset(&self) {
        let snapshot: Vec<FormFieldState> = self.fields.borrow().values().cloned().collect();
        for field in snapshot {
            field.reset();
        }
    }

    pub fn len(&self) -> usize {
        self.fields.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.borrow().is_empty()
    }
}

/// Labeled form field wrapper rendering an optional required asterisk, child control, and live
/// themed validation error message with semantic alert projection.
pub struct FormField {
    label: String,
    state: FormFieldState,
    required: bool,
    helper_text: Option<String>,
    child: ChildBuilder,
    semantic_key: Option<SemanticKey>,
}

impl FormField {
    pub fn new(
        label: impl Into<String>,
        state: FormFieldState,
        child: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        let required = state
            .rules
            .borrow()
            .iter()
            .any(|rule| matches!(rule, ValidationRule::Required));
        Self {
            label: label.into(),
            state,
            required,
            helper_text: None,
            child: Rc::new(child),
            semantic_key: None,
        }
    }

    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    pub fn helper_text(mut self, text: impl Into<String>) -> Self {
        self.helper_text = Some(text.into());
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for FormField {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let error = self.state.error.get();
        let current_val = self.state.value.get();

        let mut label_spans = vec![
            TextSpan::plain(self.label.clone())
                .bold()
                .color(tokens.text_primary),
        ];
        if self.required {
            label_spans.push(TextSpan::plain(" *").bold().color(tokens.status_danger));
        }
        let label_node = WidgetNode::rich_text(label_spans).with_style(Style {
            font_size: Some(13.0),
            font_weight: Some(FontWeight::SemiBold),
            color: Some(tokens.text_primary),
            ..Style::empty()
        });

        let mut children = vec![label_node, (self.child)(ctx)];

        if let Some(err_msg) = &error {
            let mut err_node = WidgetNode::text(err_msg.clone()).with_style(Style {
                color: Some(tokens.status_danger),
                font_size: Some(12.0),
                ..Style::empty()
            });
            if let Some(base) = &self.semantic_key
                && let Ok(err_key) = SemanticKey::new(format!("{}/error", base.as_str()))
            {
                err_node = err_node.semantics(
                    WidgetSemantics::new(err_key, SemanticRole::Alert)
                        .with_label(err_msg.clone())
                        .with_state(SemanticState {
                            live_region: LiveRegionPoliteness::Polite,
                            ..SemanticState::default()
                        }),
                );
            }
            children.push(err_node);
        } else if let Some(helper) = &self.helper_text {
            children.push(WidgetNode::text(helper.clone()).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(12.0),
                ..Style::empty()
            }));
        }

        let mut container = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 4.0,
            })),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let sem_value = match &error {
                Some(err_msg) => format!("error: {err_msg}"),
                None => current_val,
            };
            container = container.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Section)
                    .with_label(self.label.clone())
                    .with_value(sem_value),
            );
        }

        container
    }
}
