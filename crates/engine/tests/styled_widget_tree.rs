use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexLayout, FontWeight, Insets, LayoutMode, Overflow,
    Style, Transform,
};
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::{Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};

struct StaticStyledTree;

impl Component for StaticStyledTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let root_style = Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
                ..FlexLayout::row()
            })),
            width: Some(320.0),
            min_height: Some(64.0),
            padding: Some(Insets::all(12.0)),
            overflow: Some(Overflow::Clip),
            background_color: Some(Color::rgb(24, 24, 32)),
            border: Some(Border {
                width: 1.0,
                color: Color::white(),
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            transform: Some(Transform::translate(4.0, 2.0)),
            ..Style::empty()
        };

        let text_style = Style {
            color: Some(Color::white()),
            font_size: Some(16.0),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        };

        let placeholder_style = Style {
            width: Some(48.0),
            height: Some(48.0),
            margin: Some(Insets::horizontal(4.0)),
            ..Style::empty()
        };

        WidgetNode::container(vec![
            WidgetNode::text("styled-label").with_style(text_style),
            WidgetNode::text("plain-label"),
            WidgetNode::placeholder("avatar-slot").with_style(placeholder_style),
            WidgetNode::container(vec![WidgetNode::empty().with_style(Style {
                width: Some(10.0),
                ..Style::empty()
            })]),
        ])
        .with_style(root_style)
    }
}

#[test]
fn mount_styled_nodes_preserves_styles_and_leaves_unstyled_nodes_none() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(StaticStyledTree);
    let tree = rt.widget_tree().expect("tree should exist");

    let root = tree.get(root_id).expect("root should exist");
    assert_eq!(root.kind(), &WidgetKind::Container);
    assert_eq!(
        root.style(),
        Some(&Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
                ..FlexLayout::row()
            })),
            width: Some(320.0),
            min_height: Some(64.0),
            padding: Some(Insets::all(12.0)),
            overflow: Some(Overflow::Clip),
            background_color: Some(Color::rgb(24, 24, 32)),
            border: Some(Border {
                width: 1.0,
                color: Color::white(),
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            transform: Some(Transform::translate(4.0, 2.0)),
            ..Style::empty()
        })
    );

    let children = root.children();
    assert_eq!(children.len(), 4);

    let styled_text = tree.get(children[0]).expect("styled text");
    assert_eq!(styled_text.kind(), &WidgetKind::Text("styled-label".into()));
    assert_eq!(
        styled_text.style(),
        Some(&Style {
            color: Some(Color::white()),
            font_size: Some(16.0),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        })
    );

    let plain_text = tree.get(children[1]).expect("plain text");
    assert_eq!(plain_text.kind(), &WidgetKind::Text("plain-label".into()));
    assert_eq!(plain_text.style(), None);

    let placeholder = tree.get(children[2]).expect("placeholder");
    assert_eq!(
        placeholder.kind(),
        &WidgetKind::Placeholder {
            key: "avatar-slot".into()
        }
    );
    assert_eq!(
        placeholder.style(),
        Some(&Style {
            width: Some(48.0),
            height: Some(48.0),
            margin: Some(Insets::horizontal(4.0)),
            ..Style::empty()
        })
    );

    let unstyled_container = tree.get(children[3]).expect("unstyled container");
    assert_eq!(unstyled_container.style(), None);
    let empty_id = unstyled_container.children()[0];
    let empty_widget = tree.get(empty_id).expect("empty child");
    assert_eq!(empty_widget.kind(), &WidgetKind::Empty);
    assert_eq!(empty_widget.style(), None);
}

struct StyledCard {
    title: Signal<String>,
    own_bg: Signal<Color>,
}

impl Component for StyledCard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text(self.title.get()).with_style(Style {
            background_color: Some(self.own_bg.get()),
            color: Some(Color::white()),
            padding: Some(Insets::all(4.0)),
            ..Style::empty()
        })
    }
}

struct UnstyledLeaf {
    label: &'static str,
}

impl Component for UnstyledLeaf {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text(self.label)
    }
}

struct StyledParentComponent {
    card_title: Signal<String>,
    card_bg: Signal<Color>,
    outer_grow: Signal<f32>,
}

impl Component for StyledParentComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let outer_style = Style {
            flex_grow: Some(self.outer_grow.get()),
            margin: Some(Insets::vertical(10.0)),
            padding: Some(Insets::all(16.0)),
            ..Style::empty()
        };

        let outer_only_style = Style {
            width: Some(80.0),
            ..Style::empty()
        };

        WidgetNode::container(vec![
            WidgetNode::component(StyledCard {
                title: self.card_title.clone(),
                own_bg: self.card_bg.clone(),
            })
            .with_style(outer_style),
            WidgetNode::component(UnstyledLeaf {
                label: "outer-only",
            })
            .with_style(outer_only_style),
        ])
    }
}

#[test]
fn component_outer_style_merges_with_child_style_and_survives_child_rebuild() {
    let title = signal("v1".to_string());
    let bg = signal(Color::rgb(10, 20, 30));
    let grow = signal(1.0_f32);

    let mut rt = Runtime::new();
    let root_id = rt.mount(StyledParentComponent {
        card_title: title.clone(),
        card_bg: bg.clone(),
        outer_grow: grow.clone(),
    });

    let children = rt.get_widget(root_id).expect("root").children().to_vec();
    let card_id = children[0];
    let slot_only_id = children[1];

    // 初始合并：保留子组件自身 background_color / color，应用父级 flex_grow / margin，父级 padding 覆盖子级 padding。
    let card = rt.get_widget(card_id).expect("card");
    assert_eq!(
        card.style(),
        Some(&Style {
            flex_grow: Some(1.0),
            margin: Some(Insets::vertical(10.0)),
            padding: Some(Insets::all(16.0)),
            background_color: Some(Color::rgb(10, 20, 30)),
            color: Some(Color::white()),
            ..Style::empty()
        })
    );
    assert_eq!(
        rt.get_widget(slot_only_id).expect("slot-only").style(),
        Some(&Style {
            width: Some(80.0),
            ..Style::empty()
        })
    );

    // 仅子组件自身 Signal 变更触发局部重建：父级槽位样式不能丢失。
    let observed = Rc::new(RefCell::new(Vec::<WidgetChanges>::new()));
    let observed_ref = Rc::clone(&observed);
    let _sub = rt.subscribe_changes(move |changes| {
        observed_ref.borrow_mut().push(changes.clone());
    });

    title.set("v2".to_string());
    bg.set(Color::rgb(90, 100, 110));
    rt.update();

    let updated_card = rt.get_widget(card_id).expect("card after child rebuild");
    assert_eq!(updated_card.kind(), &WidgetKind::Text("v2".into()));
    assert_eq!(
        updated_card.style(),
        Some(&Style {
            flex_grow: Some(1.0),
            margin: Some(Insets::vertical(10.0)),
            padding: Some(Insets::all(16.0)),
            background_color: Some(Color::rgb(90, 100, 110)),
            color: Some(Color::white()),
            ..Style::empty()
        })
    );

    let notifications = observed.borrow();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].added.is_empty());
    assert!(notifications[0].removed.is_empty());
    assert_eq!(notifications[0].rebuilt, HashSet::from([card_id]));
    drop(notifications);

    // 父组件 Signal 更新槽位样式：保持 card_id 不变，更新合并后的外层字段。
    observed.borrow_mut().clear();
    grow.set(3.0);
    rt.update();

    let updated_card = rt.get_widget(card_id).expect("card after parent rebuild");
    assert_eq!(updated_card.style().and_then(|s| s.flex_grow), Some(3.0));
    assert_eq!(
        updated_card.style().and_then(|s| s.background_color),
        Some(Color::rgb(90, 100, 110))
    );
    let notifications = observed.borrow();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].added.is_empty());
    assert!(notifications[0].removed.is_empty());
    assert!(notifications[0].rebuilt.contains(&card_id));
}

struct DirectStyledWrapper;

impl Component for DirectStyledWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(UnstyledLeaf { label: "wrapped" }).with_style(Style {
            color: Some(Color::rgb(200, 50, 50)),
            ..Style::empty()
        })
    }
}

struct DirectWrapperRoot {
    width: Signal<f32>,
}

impl Component for DirectWrapperRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::component(DirectStyledWrapper).with_style(
            Style {
                width: Some(self.width.get()),
                ..Style::empty()
            },
        )])
    }
}

#[test]
fn direct_wrapper_component_stays_transparent_and_forwards_outer_style_to_inner_widget() {
    let width = signal(120.0_f32);
    let mut rt = Runtime::new();
    let root_id = rt.mount(DirectWrapperRoot {
        width: width.clone(),
    });
    let tree = rt.widget_tree().expect("tree");

    let wrapper_id = tree.get(root_id).expect("root").children()[0];
    let wrapper = tree.get(wrapper_id).expect("wrapper");
    assert_eq!(wrapper.kind(), &WidgetKind::Component);
    assert_eq!(wrapper.style(), None);

    let inner_id = wrapper.children()[0];
    let inner = tree.get(inner_id).expect("inner");
    assert_eq!(inner.kind(), &WidgetKind::Text("wrapped".into()));
    assert_eq!(
        inner.style(),
        Some(&Style {
            width: Some(120.0),
            color: Some(Color::rgb(200, 50, 50)),
            ..Style::empty()
        })
    );

    // Updating the outer style on the wrapper updates the forwarded inner widget style.
    width.set(240.0);
    rt.update();
    let updated_inner = rt.get_widget(inner_id).expect("inner after update");
    assert_eq!(
        updated_inner.style(),
        Some(&Style {
            width: Some(240.0),
            color: Some(Color::rgb(200, 50, 50)),
            ..Style::empty()
        })
    );
}

struct DynamicInlineStyleComponent {
    active: Signal<bool>,
    show_placeholder_style: Signal<bool>,
}

impl Component for DynamicInlineStyleComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let active_style = if self.active.get() {
            Style {
                color: Some(Color::rgb(0, 200, 0)),
                font_size: Some(18.0),
                ..Style::empty()
            }
        } else {
            Style {
                color: Some(Color::rgb(120, 120, 120)),
                font_size: Some(14.0),
                ..Style::empty()
            }
        };

        let static_sibling_style = Style {
            background_color: Some(Color::black()),
            padding: Some(Insets::all(6.0)),
            ..Style::empty()
        };

        let placeholder = if self.show_placeholder_style.get() {
            WidgetNode::placeholder("badge").with_style(Style {
                width: Some(24.0),
                height: Some(24.0),
                ..Style::empty()
            })
        } else {
            WidgetNode::placeholder("badge")
        };

        WidgetNode::container(vec![
            WidgetNode::text("status").with_style(active_style),
            WidgetNode::text("unchanged").with_style(static_sibling_style),
            placeholder,
        ])
    }
}

#[test]
fn inline_style_change_updates_snapshot_and_reports_only_changed_nodes_rebuilt() {
    let active = signal(false);
    let show_placeholder_style = signal(true);

    let mut rt = Runtime::new();
    let root_id = rt.mount(DynamicInlineStyleComponent {
        active: active.clone(),
        show_placeholder_style: show_placeholder_style.clone(),
    });

    let children = rt.get_widget(root_id).expect("root").children().to_vec();
    let status_id = children[0];
    let unchanged_id = children[1];
    let placeholder_id = children[2];

    let observed = Rc::new(RefCell::new(Vec::<WidgetChanges>::new()));
    let observed_ref = Rc::clone(&observed);
    let _sub = rt.subscribe_changes(move |changes| {
        observed_ref.borrow_mut().push(changes.clone());
    });

    // 仅变更第一个内联文本的样式（文本内容不变）。
    active.set(true);
    rt.update();

    assert_eq!(
        rt.get_widget(status_id).expect("status").style(),
        Some(&Style {
            color: Some(Color::rgb(0, 200, 0)),
            font_size: Some(18.0),
            ..Style::empty()
        })
    );

    let notifications = observed.borrow();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].added.is_empty());
    assert!(notifications[0].removed.is_empty());
    assert!(notifications[0].rebuilt.contains(&root_id));
    assert!(notifications[0].rebuilt.contains(&status_id));
    assert!(
        !notifications[0].rebuilt.contains(&unchanged_id),
        "unchanged styled sibling must not be reported as rebuilt"
    );
    assert!(
        !notifications[0].rebuilt.contains(&placeholder_id),
        "unchanged styled placeholder must not be reported as rebuilt"
    );
    drop(notifications);

    // 移除 Placeholder 的样式（Some -> None）：应更新为 None 并报告 rebuilt。
    observed.borrow_mut().clear();
    show_placeholder_style.set(false);
    rt.update();

    assert_eq!(
        rt.get_widget(placeholder_id).expect("placeholder").style(),
        None
    );
    let notifications = observed.borrow();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].rebuilt.contains(&placeholder_id));
    assert!(!notifications[0].rebuilt.contains(&status_id));
    assert!(!notifications[0].rebuilt.contains(&unchanged_id));
}
