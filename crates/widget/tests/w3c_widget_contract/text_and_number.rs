use ironside_core::component::{
    BuildContext, Component, Event, FocusEvent, Key, KeyboardEvent, Modifiers, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::style::{
    FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style, TextOverflow, TextWrap,
};
use ironside_core::text::TextEditor;
use ironside_engine::layout::{MonospaceTextMeasurer, TextMeasurer};
use ironside_reactivity::{Signal, signal};
use ironside_widget::test_seam::UiTestHarness;
use ironside_widget::{NumberInput, TextInput};

use crate::{find_widget_by_text, parent_of, primary_modifiers};

#[test]
fn nowrap_text_measures_at_content_width_and_preserves_parent_min_content() {
    struct NowrapHost;
    impl Component for NowrapHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::container(vec![
                    WidgetNode::text("Deploy Production").with_style(Style::default().nowrap()),
                ]),
                WidgetNode::container(vec![WidgetNode::text("filler")]).with_style(Style {
                    flex_grow: Some(1.0),
                    min_width: Some(0.0),
                    ..Style::default()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    cross_align: FlexAlign::Center,
                    gap: 8.0,
                    ..FlexLayout::default()
                })),
                ..Style::default()
            })
        }
    }

    let h = UiTestHarness::mount(NowrapHost, Size::new(80.0, 80.0));
    let label_id = find_widget_by_text(&h, "Deploy Production");
    let wrapper_id = parent_of(&h, label_id);
    let label_rect = h.layout().geometry(label_id).unwrap().rect;
    let wrapper_rect = h.layout().geometry(wrapper_id).unwrap().rect;

    let single_line_h = MonospaceTextMeasurer::default()
        .measure("Deploy Production", Some(&Style::default().nowrap()), None)
        .height;
    let full_w = MonospaceTextMeasurer::default()
        .measure("Deploy Production", Some(&Style::default().nowrap()), None)
        .width;

    assert_eq!(
        label_rect.height, single_line_h,
        "nowrap text must stay strictly single-line height even inside a narrow 80px parent"
    );
    assert!(
        label_rect.width >= full_w - 0.5,
        "nowrap text must measure at its intrinsic content width ({full_w}), got {}",
        label_rect.width
    );
    assert!(
        wrapper_rect.width >= full_w - 0.5,
        "parent container min-content must not crush nowrap child ({full_w}), got {}",
        wrapper_rect.width
    );
}

#[test]
fn ellipsis_text_synchronizes_layout_height_to_single_line() {
    struct EllipsisHost;
    impl Component for EllipsisHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::text("Very long single-line label that must ellipsize cleanly")
                    .with_style(Style {
                        text_overflow: Some(TextOverflow::Ellipsis),
                        overflow: Some(Overflow::Clip),
                        ..Style::default()
                    }),
                WidgetNode::text("First line\nSecond line should not expand layout height")
                    .with_style(Style {
                        text_overflow: Some(TextOverflow::Ellipsis),
                        overflow: Some(Overflow::Clip),
                        ..Style::default()
                    }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 4.0,
                    ..FlexLayout::default()
                })),
                width: Some(90.0),
                ..Style::default()
            })
        }
    }

    let h = UiTestHarness::mount(EllipsisHost, Size::new(90.0, 200.0));
    let measurer = MonospaceTextMeasurer::default();
    let single_line_h = measurer.measure("M", None, None).height;

    let first = find_widget_by_text(
        &h,
        "Very long single-line label that must ellipsize cleanly",
    );
    let second = find_widget_by_text(
        &h,
        "First line\nSecond line should not expand layout height",
    );

    let first_rect = h.layout().geometry(first).unwrap().rect;
    let second_rect = h.layout().geometry(second).unwrap().rect;

    assert_eq!(
        first_rect.height, single_line_h,
        "Ellipsis text in narrow 90px container must have single-line layout height"
    );
    assert!(
        first_rect.width <= 90.0 + 0.5,
        "Ellipsis text width must clamp to available container width (<= 90), got {}",
        first_rect.width
    );
    assert_eq!(
        second_rect.height, single_line_h,
        "Ellipsis text containing newlines must synchronize layout height to single-line height"
    );
}

#[test]
fn single_line_text_input_placeholder_uses_single_line_clipping() {
    let editor = signal(TextEditor::new());
    struct PlaceholderHost {
        editor: Signal<TextEditor>,
    }
    impl Component for PlaceholderHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(
                TextInput::new(self.editor)
                    .width(96.0)
                    .placeholder("Enter a very long placeholder description that overflows"),
            )
        }
    }

    let mut h = UiTestHarness::mount(PlaceholderHost { editor }, Size::new(200.0, 120.0));
    let single_line_h = MonospaceTextMeasurer::default()
        .measure(
            "M",
            Some(&Style {
                font_size: Some(14.0),
                ..Style::empty()
            }),
            None,
        )
        .height;

    let ph_unfocused = find_widget_by_text(
        &h,
        "Enter a very long placeholder description that overflows",
    );
    let unfocused_style = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(ph_unfocused)
        .unwrap()
        .style()
        .unwrap();
    assert_eq!(unfocused_style.text_wrap, Some(TextWrap::NoWrap));
    assert_eq!(
        h.layout().geometry(ph_unfocused).unwrap().rect.height,
        single_line_h,
        "unfocused single-line TextInput placeholder must stay single-line height"
    );

    let input_id = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()[0];
    let _ = h.runtime_mut().set_focus(Some(input_id));
    h.update();

    let ph_focused = find_widget_by_text(
        &h,
        "Enter a very long placeholder description that overflows",
    );
    let focused_style = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(ph_focused)
        .unwrap()
        .style()
        .unwrap();
    assert_eq!(focused_style.text_wrap, Some(TextWrap::NoWrap));
    assert_eq!(
        h.layout().geometry(ph_focused).unwrap().rect.height,
        single_line_h,
        "focused single-line TextInput placeholder must stay single-line height"
    );

    let measurer = MonospaceTextMeasurer::default();
    let scene = ironside_engine::layout::SceneBuilder::build_for_runtime_with_measurer(
        h.runtime(),
        h.layout(),
        &measurer,
    )
    .expect("scene");
    let placeholder_idx = scene
        .draw_calls
        .iter()
        .position(|dc| matches!(dc, ironside_core::scene::DrawCall::Text { text, .. } if text == "Enter a very long placeholder description that overflows"))
        .expect("placeholder draw call emitted");
    let ts = scene
        .text_style_for(placeholder_idx)
        .expect("placeholder must carry explicit SceneTextStyle metadata");
    assert!(
        ts.no_wrap,
        "single-line placeholder draw call must propagate SceneTextStyle.no_wrap = true"
    );
    assert_eq!(ts.box_width, None);
}

#[test]
fn number_input_preserves_mid_draft_typing_until_enter_or_blur_and_reverts_on_escape() {
    let num = signal(50.0_f64);
    let changes = signal(0usize);

    struct NumHost {
        num: Signal<f64>,
        changes: Signal<usize>,
    }
    impl Component for NumHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let changes = self.changes;
            WidgetNode::component(
                NumberInput::new(self.num, 10.0, 100.0)
                    .step(1.0)
                    .on_change(move |_| changes.update(|n| *n += 1)),
            )
        }
    }

    let mut h = UiTestHarness::mount(NumHost { num, changes }, Size::new(240.0, 80.0));
    let num_id = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()[0];

    // Type "2" when min=10 -> must NOT clamp to 10 or emit on_change mid-typing!
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_id,
            key: Key::Character("2".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.update();
    assert_eq!(num.get(), 50.0);
    assert_eq!(changes.get(), 0);
    let _ = find_widget_by_text(&h, "2");

    // Type "5" -> draft is "25", still uncommitted.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_id,
            key: Key::Character("5".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.update();
    assert_eq!(num.get(), 50.0);
    assert_eq!(changes.get(), 0);
    let _ = find_widget_by_text(&h, "25");

    // Press Enter -> commits 25.0 and emits on_change once.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_id,
            key: Key::Enter,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.update();
    assert_eq!(num.get(), 25.0);
    assert_eq!(changes.get(), 1);

    // Invalid draft reverted on Escape.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_id,
            key: Key::Character("-".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_id,
            key: Key::Escape,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.update();
    assert_eq!(num.get(), 25.0);
    let _ = find_widget_by_text(&h, "25");

    // Out-of-range draft committed and clamped on blur.
    for ch in ["2", "0", "0"] {
        h.runtime_mut()
            .dispatch_event(Event::Keyboard(KeyboardEvent {
                widget_id: num_id,
                key: Key::Character(ch.into()),
                modifiers: Modifiers::default(),
            }))
            .unwrap();
    }
    assert_eq!(num.get(), 25.0);
    h.runtime_mut()
        .dispatch_event(Event::Focus(FocusEvent {
            widget_id: num_id,
            focused: false,
        }))
        .unwrap();
    h.update();
    assert_eq!(num.get(), 100.0);
    assert_eq!(changes.get(), 2);

    // Invalid draft reverted on blur without emitting on_change.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_id,
            key: Key::Character("-".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Focus(FocusEvent {
            widget_id: num_id,
            focused: false,
        }))
        .unwrap();
    h.update();
    assert_eq!(num.get(), 100.0);
    assert_eq!(changes.get(), 2);
}

#[test]
fn text_input_instances_share_process_default_clipboard() {
    struct DualInputHost {
        src: Signal<TextEditor>,
        dst: Signal<TextEditor>,
    }
    impl Component for DualInputHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::component(TextInput::new(self.src).width(180.0)),
                WidgetNode::component(TextInput::new(self.dst).width(180.0)),
            ])
        }
    }

    let src = signal(TextEditor::with_text("shared-clip-payload"));
    let dst = signal(TextEditor::new());
    let mut h = UiTestHarness::mount(DualInputHost { src, dst }, Size::new(300.0, 120.0));
    let children = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()
        .to_vec();
    let (src_id, dst_id) = (children[0], children[1]);
    let prim = primary_modifiers();

    // Select all + copy from first TextInput using default clipboard.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: src_id,
            key: Key::Character("a".into()),
            modifiers: prim,
        }))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: src_id,
            key: Key::Character("c".into()),
            modifiers: prim,
        }))
        .unwrap();

    // Paste into second TextInput without passing a custom clipboard.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: dst_id,
            key: Key::Character("v".into()),
            modifiers: prim,
        }))
        .unwrap();
    h.update();
    assert_eq!(dst.get().text, "shared-clip-payload");
}
