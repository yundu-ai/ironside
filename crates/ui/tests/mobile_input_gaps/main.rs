use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{TextInput, TextInputMode};

mod ime_bridge;
mod orientation_and_haptics;
mod touch_and_overscroll;

pub(crate) struct ScrollAndInputPage {
    pub(crate) editor: Signal<TextEditor>,
}

impl Component for ScrollAndInputPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut rows = Vec::new();
        for i in 0..20 {
            rows.push(
                WidgetNode::container(vec![WidgetNode::text(format!("Row {i}"))]).with_style(
                    Style {
                        width: Some(300.0),
                        height: Some(30.0),
                        flex_shrink: Some(0.0),
                        background_color: Some(Color::rgb(30, 35, 45)),
                        ..Style::default()
                    },
                ),
            );
        }

        let scroll_box = WidgetNode::container(rows).with_style(Style {
            width: Some(300.0),
            height: Some(150.0),
            overflow: Some(Overflow::Scroll),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                ..FlexLayout::default()
            })),
            ..Style::default()
        });

        let input = WidgetNode::component(
            TextInput::new(self.editor)
                .mode(TextInputMode::SingleLine)
                .width(280.0),
        );

        WidgetNode::container(vec![scroll_box, input]).with_style(Style {
            width: Some(320.0),
            height: Some(400.0),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}
