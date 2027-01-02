//! First-class layout composition primitives (`row`, `col`, `stack`, `grid`, `spacer`, `comp`),
//! zero-macro fluent styling (`StyledNode`, `text`, `primary_button`), and inline interactive
//! event wrappers.

mod fluent;
mod layout_helpers;
mod rsx_children;
mod semantics_ops;
mod style_ops;

pub use fluent::{StyledNode, primary_button, text};
pub use layout_helpers::{
    IntoWidgetNode, block, col, comp, container, empty, grid, grid_cols, keyed_comp, row, spacer,
    spacer_px, stack,
};
pub use rsx_children::IntoRsxChildren;

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
};
use ironside_core::style::{CursorShape, Style};

type InlineEventHandler = Rc<dyn Fn(&Event) -> EventPropagation>;

/// Lightweight inline [`Component`] wrapper that attaches event handlers and focusability
/// directly to a single target [`WidgetNode`] without defining a dedicated component struct.
pub struct Interactive {
    node: RefCell<Option<WidgetNode>>,
    handlers: Vec<InlineEventHandler>,
    focusable: Option<bool>,
}

impl Interactive {
    pub fn new(node: WidgetNode) -> Self {
        Self {
            node: RefCell::new(Some(node)),
            handlers: Vec::new(),
            focusable: None,
        }
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = Some(focusable);
        self
    }

    pub fn on_event(mut self, handler: impl Fn(&Event) -> EventPropagation + 'static) -> Self {
        self.handlers.push(Rc::new(handler));
        self
    }

    pub fn on_click(self, handler: impl Fn() + 'static) -> Self {
        self.on_event(move |ev| {
            if let Event::Pointer(p) = ev
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                handler();
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        })
    }

    pub fn into_node(self) -> WidgetNode {
        WidgetNode::component(self)
    }
}

impl From<Interactive> for WidgetNode {
    fn from(value: Interactive) -> Self {
        value.into_node()
    }
}

impl Component for Interactive {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if let Some(focusable) = self.focusable {
            ctx.set_focusable(focusable);
        }
        for handler in &self.handlers {
            let h = Rc::clone(handler);
            ctx.on_event(move |ev| h(ev));
        }
        self.node
            .borrow_mut()
            .take()
            .unwrap_or_else(WidgetNode::empty)
    }
}

/// Wraps any [`WidgetNode`] in an [`Interactive`] builder for inline event/focus attachment.
pub fn interactive(node: WidgetNode) -> Interactive {
    Interactive::new(node)
}

/// Attaches a left-click callback directly to `node` (also sets `CursorShape::Pointer` while
/// preserving existing inline styles).
pub fn on_click(node: WidgetNode, handler: impl Fn() + 'static) -> WidgetNode {
    let styled = node.merge_style(Style::empty().cursor(CursorShape::Pointer));
    Interactive::new(styled).on_click(handler).into_node()
}

/// Attaches a general [`Event`] handler directly to `node`.
pub fn on_event(
    node: WidgetNode,
    handler: impl Fn(&Event) -> EventPropagation + 'static,
) -> WidgetNode {
    Interactive::new(node).on_event(handler).into_node()
}
