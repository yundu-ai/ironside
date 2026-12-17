use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEvent, WidgetNode,
    WidgetSemantics,
};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, FlexLayout, LayoutMode, Style};
use ironside_engine::runtime::Runtime;
use ironside_widget::ui;

struct MacroPage {
    show_banner: bool,
    items: Vec<String>,
    clicks: Rc<Cell<usize>>,
}

impl Component for MacroPage {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let clicks = Rc::clone(&self.clicks);
        let root_style = Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            background_color: Some(Color::rgb(20, 24, 30)),
            ..Style::default()
        };
        let root_sem =
            WidgetSemantics::new(SemanticKey::new("page").unwrap(), SemanticRole::Document)
                .with_label("Page");

        ui! {
            container {
                style: root_style,
                semantics: root_sem,
                focusable(ctx): true,
                on_event(ctx): move |ev| {
                    if matches!(ev, Event::Pointer(_)) {
                        clicks.set(clicks.get() + 1);
                    }
                    EventPropagation::Continue
                },
                if self.show_banner {
                    text("Welcome") {
                        semantics: WidgetSemantics::new(
                            SemanticKey::new("page/banner").unwrap(),
                            SemanticRole::Status,
                        ).with_label("Welcome"),
                    }
                } else {
                    empty
                }
                for (idx, item) in self.items.iter().enumerate() {
                    text(item.clone()) {
                        semantics: WidgetSemantics::new(
                            SemanticKey::new(format!("page/item:{idx}")).unwrap(),
                            SemanticRole::ListItem,
                        ).with_label(item.clone()),
                    }
                }
            }
        }
    }
}

struct ManualPage {
    show_banner: bool,
    items: Vec<String>,
    clicks: Rc<Cell<usize>>,
}

impl Component for ManualPage {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let clicks = Rc::clone(&self.clicks);
        ctx.set_focusable(true);
        ctx.on_event(move |ev| {
            if matches!(ev, Event::Pointer(_)) {
                clicks.set(clicks.get() + 1);
            }
            EventPropagation::Continue
        });
        let mut children = Vec::new();
        if self.show_banner {
            children.push(
                WidgetNode::text("Welcome").semantics(
                    WidgetSemantics::new(
                        SemanticKey::new("page/banner").unwrap(),
                        SemanticRole::Status,
                    )
                    .with_label("Welcome"),
                ),
            );
        } else {
            children.push(WidgetNode::empty());
        }
        for (idx, item) in self.items.iter().enumerate() {
            children.push(
                WidgetNode::text(item.clone()).semantics(
                    WidgetSemantics::new(
                        SemanticKey::new(format!("page/item:{idx}")).unwrap(),
                        SemanticRole::ListItem,
                    )
                    .with_label(item.clone()),
                ),
            );
        }
        WidgetNode::container(children)
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                background_color: Some(Color::rgb(20, 24, 30)),
                ..Style::default()
            })
            .semantics(
                WidgetSemantics::new(SemanticKey::new("page").unwrap(), SemanticRole::Document)
                    .with_label("Page"),
            )
    }
}

#[test]
fn ui_macro_produces_identical_widget_tree_and_semantic_tree_to_manual_builders() {
    let macro_clicks = Rc::new(Cell::new(0));
    let manual_clicks = Rc::new(Cell::new(0));

    let items = vec!["Alpha".to_string(), "Beta".to_string()];

    let mut rt_macro = Runtime::new();
    let macro_root = rt_macro.mount(MacroPage {
        show_banner: true,
        items: items.clone(),
        clicks: Rc::clone(&macro_clicks),
    });

    let mut rt_manual = Runtime::new();
    let manual_root = rt_manual.mount(ManualPage {
        show_banner: true,
        items,
        clicks: Rc::clone(&manual_clicks),
    });

    assert_eq!(rt_macro.widget_tree(), rt_manual.widget_tree());
    assert_eq!(
        rt_macro.is_focusable(macro_root),
        rt_manual.is_focusable(manual_root)
    );
    assert_eq!(
        rt_macro
            .project_semantic_tree(SemanticKey::new("fallback").unwrap(), "Fallback")
            .unwrap(),
        rt_manual
            .project_semantic_tree(SemanticKey::new("fallback").unwrap(), "Fallback")
            .unwrap()
    );

    rt_macro
        .dispatch_event(Event::Pointer(PointerEvent::down(
            macro_root,
            (0.0, 0.0),
            PointerButton::Left,
        )))
        .unwrap();
    rt_manual
        .dispatch_event(Event::Pointer(PointerEvent::down(
            manual_root,
            (0.0, 0.0),
            PointerButton::Left,
        )))
        .unwrap();
    assert_eq!(macro_clicks.get(), 1);
    assert_eq!(manual_clicks.get(), 1);
}
