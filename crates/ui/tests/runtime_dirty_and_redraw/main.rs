use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Key, Modifiers, PointerButton, PointerEventKind, PointerType,
    ScrollDelta, WidgetNode,
};
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::DrawCall;
use ironside_core::style::{
    Color, FlexLayout, LayoutMode, Overflow, StateStyle, Style, StyleTransition, TransitionEasing,
};
use ironside_core::text::TextEditor;
use ironside_core::widget::WidgetKind;
use ironside_reactivity::Signal;
use ironside_render_terminal::{TerminalApp, TerminalColorMode, TerminalInput};
use ironside_ui::DesktopApp;
use ironside_widget::{
    Button, CodeEditor, ComboBox, DatePicker, Dialog, DropdownMenu, MenuItem, Popover,
    SelectOption, SimpleDate, TextInput, TextInputMode, Tooltip,
};

mod part_1;
mod part_2;

struct HoverTransitionAndScrollHost;

impl Component for HoverTransitionAndScrollHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let base_bg = Color::rgb(20, 40, 60);
        let hover_bg = Color::rgb(220, 40, 60);
        let hover_box =
            WidgetNode::container(vec![WidgetNode::text("HoverTarget")]).with_style(Style {
                width: Some(120.0),
                height: Some(40.0),
                background_color: Some(base_bg),
                states: Some(Box::new(StateStyle {
                    hovered: Style {
                        background_color: Some(hover_bg),
                        ..Style::empty()
                    },
                    ..StateStyle::default()
                })),
                transition: Some(StyleTransition {
                    duration_ms: 200,
                    easing: TransitionEasing::Linear,
                }),
                ..Style::default()
            });

        let list = WidgetNode::container(
            (0..10)
                .map(|i| {
                    WidgetNode::container(vec![WidgetNode::text(format!("Row {i}"))]).with_style(
                        Style {
                            width: Some(180.0),
                            height: Some(36.0),
                            flex_shrink: Some(0.0),
                            ..Style::default()
                        },
                    )
                })
                .collect(),
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(100.0),
            overflow: Some(Overflow::Auto),
            ..Style::default()
        });

        WidgetNode::container(vec![hover_box, list]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(320.0),
            height: Some(240.0),
            ..Style::default()
        })
    }
}

struct OutsideDismissHarness {
    dialog_open: Signal<bool>,
    popover_open: Signal<bool>,
    menu_open: Signal<bool>,
    combo_open: Signal<bool>,
    date_open: Signal<bool>,
    behind_clicks: Rc<RefCell<usize>>,
}

impl Component for OutsideDismissHarness {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let clicks = Rc::clone(&self.behind_clicks);
        let behind = WidgetNode::component(
            Button::new("Behind").on_click(move || *clicks.borrow_mut() += 1),
        );

        let dialog = WidgetNode::component(Dialog::new(self.dialog_open, "Confirm", |_| {
            WidgetNode::text("Dialog body")
        }));
        let popover = WidgetNode::component(Popover::new(
            self.popover_open,
            |_| WidgetNode::text("PopTrigger"),
            |_| WidgetNode::text("PopBody"),
        ));
        let menu = WidgetNode::component(
            DropdownMenu::new(
                self.menu_open,
                vec![MenuItem::new("a", "Alpha"), MenuItem::new("b", "Beta")],
            )
            .anchor_point(Point::new(260.0, 120.0)),
        );
        let combo = WidgetNode::component(
            ComboBox::new(
                vec![
                    SelectOption::new("rs", "Rust"),
                    SelectOption::new("go", "Go"),
                ],
                Signal::new(String::new()),
            )
            .open_signal(self.combo_open),
        );
        let picker = WidgetNode::component(
            DatePicker::new(Signal::new(SimpleDate::new(2026, 12, 24))).open_signal(self.date_open),
        );

        WidgetNode::container(vec![behind, dialog, popover, menu, combo, picker]).with_style(
            Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(640.0),
                height: Some(480.0),
                ..Style::default()
            },
        )
    }
}

struct CodeEditorAndButtonApp {
    code: Signal<TextEditor>,
    multiline: Signal<TextEditor>,
}

impl Component for CodeEditorAndButtonApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(
                CodeEditor::new(self.code)
                    .tab_size(2)
                    .width(360.0)
                    .height(100.0),
            ),
            WidgetNode::component(Button::new("NextBtn")),
            WidgetNode::component(
                TextInput::new(self.multiline)
                    .mode(TextInputMode::MultiLine)
                    .width(360.0)
                    .height(80.0),
            ),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(400.0),
            height: Some(320.0),
            ..Style::default()
        })
    }
}

struct TooltipDelayHost {
    visible: Signal<bool>,
}

impl Component for TooltipDelayHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(
                Tooltip::new("Delayed Hint", |_| {
                    WidgetNode::container(vec![WidgetNode::text("Trigger")]).with_style(Style {
                        width: Some(100.0),
                        height: Some(30.0),
                        ..Style::default()
                    })
                })
                .delay_ms(300)
                .visible_signal(self.visible),
            ),
            WidgetNode::container(vec![WidgetNode::text("Elsewhere")]).with_style(Style {
                width: Some(100.0),
                height: Some(30.0),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(300.0),
            height: Some(200.0),
            ..Style::default()
        })
    }
}

struct TerminalScrollAndOverlayHost {
    pop_open: Signal<bool>,
    clicked_item: Signal<Option<usize>>,
}

impl Component for TerminalScrollAndOverlayHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items: Vec<WidgetNode> = (0..10)
            .map(|i| {
                let clicked = self.clicked_item;
                WidgetNode::component(
                    Button::new(format!("Item{i}")).on_click(move || clicked.set(Some(i))),
                )
                .with_style(Style {
                    height: Some(1.0),
                    padding: Some(ironside_core::geometry::Insets::all(0.0)),
                    border: Some(ironside_core::style::Border {
                        width: 0.0,
                        color: ironside_core::style::Color::transparent(),
                        style: ironside_core::style::BorderStyle::Solid,
                    }),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                })
            })
            .collect();

        let scroll_list = WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(20.0),
            height: Some(4.0),
            overflow: Some(Overflow::Auto),
            ..Style::empty()
        });

        let pop = WidgetNode::component(Popover::new(
            self.pop_open,
            |_| WidgetNode::text("PopBtn"),
            |_| WidgetNode::text("PopContent"),
        ));

        WidgetNode::container(vec![scroll_list, pop]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(30.0),
            height: Some(10.0),
            ..Style::empty()
        })
    }
}

struct ScrollableDisabledButtonsApp;

impl Component for ScrollableDisabledButtonsApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items: Vec<WidgetNode> = (0..6)
            .map(|i| {
                WidgetNode::component(Button::new(format!("Btn{i}"))).with_style(Style {
                    width: Some(160.0),
                    height: Some(40.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                })
            })
            .collect();
        WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(90.0),
            overflow: Some(Overflow::Auto),
            ..Style::default()
        })
    }
}
