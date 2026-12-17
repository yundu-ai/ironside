//! Toggle [`Switch`] control mapped to `SemanticRole::Switch` (issue 21).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{CursorShape, Style};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type BoolCallback = Rc<dyn Fn(bool)>;

/// Toggle switch mapped to `SemanticRole::Switch`, degrading to `[ON]` / `[OFF]` on terminals.
pub struct Switch {
    label: String,
    checked: Signal<bool>,
    disabled: bool,
    on_change: Option<BoolCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Switch {
    pub fn new(label: impl Into<String>, checked: Signal<bool>) -> Self {
        Self {
            label: label.into(),
            checked,
            disabled: false,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Switch {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        let checked_sig = self.checked.clone();
        let disabled = self.disabled;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let toggled = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter) || matches!(&k.key, Key::Character(c) if c == " ")
                }
                _ => false,
            };
            if toggled {
                let next = !checked_sig.get();
                checked_sig.set(next);
                if let Some(cb) = &on_change {
                    cb(next);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let is_on = self.checked.get();
        let pill = if is_on { "[ON]" } else { "[OFF]" };
        let mut node = WidgetNode::container(vec![
            WidgetNode::text(format!("{} {pill}", self.label)).with_style(Style {
                color: Some(if is_on {
                    tokens.text_on_accent
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
            background_color: Some(if is_on {
                tokens.status_success
            } else {
                tokens.surface_control
            }),
            corner_radius: Some(12.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                checked: Some(is_on),
                disabled: self.disabled,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Switch)
                    .with_label(self.label.clone())
                    .with_state(state),
            );
        }
        node
    }
}
