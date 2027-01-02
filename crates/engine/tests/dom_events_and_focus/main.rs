mod focus_and_inert;
mod modal_trap;
mod propagation;

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, FocusEvent, KeyboardEvent, WidgetNode,
};
use ironside_core::style::Style;

#[derive(Clone)]
pub struct SimpleFocusable {
    pub label: &'static str,
    pub tab_index: Option<i32>,
    pub inert: bool,
    pub log: Rc<RefCell<Vec<String>>>,
}

impl Component for SimpleFocusable {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if self.tab_index.is_some() {
            ctx.set_tab_index(self.tab_index);
        } else {
            ctx.set_focusable(true);
        }
        ctx.set_inert(self.inert);
        let label = self.label;
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            match event {
                Event::Focus(FocusEvent { focused, .. }) => {
                    log.borrow_mut().push(format!("{label}:focus({focused})"));
                }
                Event::FocusIn(_) => {
                    log.borrow_mut().push(format!("{label}:focusin"));
                }
                Event::FocusOut(_) => {
                    log.borrow_mut().push(format!("{label}:focusout"));
                }
                Event::Keyboard(KeyboardEvent { key, .. }) => {
                    log.borrow_mut().push(format!("{label}:key({key:?})"));
                }
                _ => {}
            }
            EventPropagation::Continue
        });
        WidgetNode::container(vec![WidgetNode::text(self.label)]).with_style(Style {
            width: Some(60.0),
            height: Some(30.0),
            ..Style::default()
        })
    }
}
