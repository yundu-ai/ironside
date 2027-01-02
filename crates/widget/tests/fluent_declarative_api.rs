use ironside_core::component::{
    BuildContext, Component, PointerButton, PointerEvent, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::style::{Color, LayoutMode};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};
use ironside_widget::{StyledNode, col, primary_button, row, spacer, text, ui};

struct FluentCounter(Signal<usize>);

impl Component for FluentCounter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let n = self.0.get();
        col([
            row([
                text(format!("Count: {n}")).title_md(),
                spacer(),
                primary_button("Add", self.0.updater(|v| *v += 1)),
            ])
            .items_center()
            .gap(8.0),
            text("Subtitle").muted().p_start(4.0),
        ])
        .surface()
        .p(16.0)
        .gap(10.0)
    }
}

struct MacroShorthandCard(Signal<usize>);

impl Component for MacroShorthandCard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let n = self.0.get();
        ui! {
            col {
                p: 16.0,
                gap: 10.0,
                bg: Color::rgb(18, 22, 32),
                rounded: 8.0,
                row {
                    items_center: true,
                    gap: 8.0,
                    text(format!("Macro: {n}")) {
                        font_size: 18.0,
                        bold: true,
                        color: Color::white(),
                    }
                    container {
                        px: 10.0,
                        py: 6.0,
                        bg: Color::rgb(59, 130, 246),
                        rounded: 6.0,
                        cursor_pointer: true,
                        focusable: true,
                        on_click: self.0.updater(|v| *v += 1),
                        text("Bump") { color: Color::white() }
                    }
                }
            }
        }
    }
}

#[test]
fn zero_macro_fluent_builders_and_signal_updater_drive_interactive_counter() {
    let count = signal(0usize);
    let mut rt = Runtime::new();
    let root = rt.mount(FluentCounter(count));
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::tight(Size::new(360.0, 120.0)),
        &MonospaceTextMeasurer::default(),
    );

    // Verify fluent chained calls merge styles cumulatively rather than overwriting earlier props.
    let root_style = rt
        .widget_tree()
        .unwrap()
        .get(root)
        .unwrap()
        .style()
        .unwrap();
    assert!(root_style.background_color.is_some());
    assert!(root_style.padding.is_some());
    assert!(
        matches!(root_style.layout, Some(LayoutMode::Flex(ref f)) if (f.gap - 10.0).abs() < 1e-4)
    );

    // Find the clickable Button inside the row and dispatch a left click.
    let tree = rt.widget_tree().unwrap();
    let row_id = tree.get(root).unwrap().children()[0];
    let btn_id = tree.get(row_id).unwrap().children()[2];
    let rect = layout.geometry(btn_id).unwrap().rect;
    let pos = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    rt.dispatch_pointer(
        Some(btn_id),
        PointerEvent::down(btn_id, pos, PointerButton::Left),
    )
    .unwrap();
    let mut up = PointerEvent::down(btn_id, pos, PointerButton::Left);
    up.kind = PointerEventKind::Up;
    rt.dispatch_pointer(Some(btn_id), up).unwrap();
    rt.update();
    assert_eq!(count.get(), 1);
}

#[test]
fn compact_ui_macro_style_shorthands_compile_and_handle_clicks() {
    let count = signal(5usize);
    let mut rt = Runtime::new();
    let root = rt.mount(MacroShorthandCard(count));
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::tight(Size::new(360.0, 120.0)),
        &MonospaceTextMeasurer::default(),
    );

    let root_style = rt
        .widget_tree()
        .unwrap()
        .get(root)
        .unwrap()
        .style()
        .unwrap();
    assert!(
        matches!(root_style.layout, Some(LayoutMode::Flex(ref f)) if (f.gap - 10.0).abs() < 1e-4)
    );
    assert_eq!(root_style.corner_radius, Some(8.0));

    let row_id = rt.widget_tree().unwrap().get(root).unwrap().children()[0];
    let btn_id = rt.widget_tree().unwrap().get(row_id).unwrap().children()[1];
    let rect = layout.geometry(btn_id).unwrap().rect;
    let pos = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    rt.dispatch_pointer(
        Some(btn_id),
        PointerEvent::down(btn_id, pos, PointerButton::Left),
    )
    .unwrap();
    rt.update();
    assert_eq!(count.get(), 6);
}

fn unwrap_style(node: &WidgetNode) -> &ironside_core::style::Style {
    match node {
        WidgetNode::Text { style, .. }
        | WidgetNode::Container { style, .. }
        | WidgetNode::Component { style, .. } => style.as_ref().expect("node must have style"),
        other => panic!("unexpected node variant: {other:?}"),
    }
}

#[test]
fn fluent_layout_alignment_grid_and_stack_modifiers_preserve_sibling_fields() {
    use ironside_core::style::{FlexAlign, FlexDirection, FlexWrap, GridTrack, StackAlign};
    use ironside_widget::ergonomics::{block, grid_cols, stack};

    let bar = row([text("Left"), text("Right")])
        .justify_between()
        .items_center()
        .gap(12.0)
        .flex_wrap()
        .grow(1.0)
        .shrink(0.0)
        .basis(160.0)
        .self_align(FlexAlign::Stretch);
    let bar_style = unwrap_style(&bar);
    match &bar_style.layout {
        Some(LayoutMode::Flex(f)) => {
            assert_eq!(f.direction, FlexDirection::Row);
            assert_eq!(f.main_align, FlexAlign::SpaceBetween);
            assert_eq!(f.cross_align, FlexAlign::Center);
            assert_eq!(f.gap, 12.0);
        }
        other => panic!("expected Flex(Row), got {other:?}"),
    }
    assert_eq!(bar_style.flex_wrap, Some(FlexWrap::Wrap));
    assert_eq!(bar_style.flex_grow, Some(1.0));
    assert_eq!(bar_style.flex_shrink, Some(0.0));
    assert_eq!(bar_style.flex_basis, Some(160.0));
    assert_eq!(bar_style.align_self, Some(FlexAlign::Stretch));

    let deck = stack([block().size(120.0, 80.0)]).stack_align(StackAlign::Center);
    assert!(matches!(
        unwrap_style(&deck).layout,
        Some(LayoutMode::Stack(s)) if s.align == StackAlign::Center
    ));

    let board = grid_cols(3, [text("A"), text("B"), text("C")])
        .row_gap(8.0)
        .col_gap(16.0);
    match &unwrap_style(&board).layout {
        Some(LayoutMode::Grid(g)) => {
            assert_eq!(g.columns, vec![GridTrack::Fr(1.0); 3]);
            assert_eq!(g.row_gap, 8.0);
            assert_eq!(g.column_gap, 16.0);
        }
        other => panic!("expected Grid layout, got {other:?}"),
    }

    let spanned = block().grid_cols(2).grid_col_span(2).grid_row_span(1);
    let sp_style = unwrap_style(&spanned);
    assert_eq!(sp_style.grid_column_span, Some(2));
    assert_eq!(sp_style.grid_row_span, Some(1));
}

#[test]
fn fluent_sizing_spacing_positioning_overflow_visuals_and_typography_compose_cleanly() {
    use ironside_core::geometry::{Insets, Transform};
    use ironside_core::style::{
        BorderStyle, BoxShadow, CornerRadii, CursorShape, FontWeight, LayoutDirection,
        LinearGradient, Overflow, Position, Style, TextModifiers, TextOverflow, TransitionEasing,
        WidgetInteractionState,
    };
    use ironside_core::text::TextAlign;
    use ironside_widget::ergonomics::block;

    // Padding and margin chains accumulate per-side instead of clobbering earlier sides.
    let card = block()
        .w_full()
        .h_pct(50.0)
        .min_w(120.0)
        .min_h(48.0)
        .max_w(640.0)
        .max_h(320.0)
        .aspect_ratio(16.0 / 9.0)
        .px(14.0)
        .py(8.0)
        .pt(4.0)
        .mx(10.0)
        .my(6.0)
        .mb(12.0)
        .relative()
        .top(2.0)
        .right(4.0)
        .bottom(6.0)
        .left(8.0)
        .z(10)
        .overflow_hidden()
        .scroll_y()
        .bg(Color::rgb(248, 214, 99))
        .gradient(LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(10, 20, 30),
            end: Color::rgb(40, 50, 60),
        })
        .border_width(2.0)
        .border_color(Color::rgb(17, 17, 17))
        .rounded(24.0)
        .rounded_corners(CornerRadii::uniform(12.0))
        .shadow(BoxShadow {
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 12.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 48),
        })
        .opacity(0.95)
        .transform(Transform::translate(12.0, -4.0))
        .backdrop_blur(10.0)
        .cursor(CursorShape::Grab)
        .hover_style(Style::empty().opacity(1.0))
        .focus_style(Style::empty().border(2.0, Color::rgb(59, 130, 246)))
        .transition(180, TransitionEasing::EaseOut);

    let s = unwrap_style(&card);
    assert_eq!(s.width_percent, Some(100.0));
    assert_eq!(s.height_percent, Some(50.0));
    assert_eq!(s.min_width, Some(120.0));
    assert_eq!(s.min_height, Some(48.0));
    assert_eq!(s.max_width, Some(640.0));
    assert_eq!(s.max_height, Some(320.0));
    assert_eq!(s.aspect_ratio, Some(16.0 / 9.0));
    assert_eq!(s.padding, Some(Insets::new(4.0, 14.0, 8.0, 14.0)));
    assert_eq!(s.margin, Some(Insets::new(6.0, 10.0, 12.0, 10.0)));
    assert_eq!(s.position, Some(Position::Relative));
    assert_eq!(
        s.inset,
        Some(Insets::new(Some(2.0), Some(4.0), Some(6.0), Some(8.0)))
    );
    assert_eq!(s.z_index, Some(10));
    assert_eq!(s.overflow, Some(Overflow::Clip));
    assert_eq!(s.overflow_y, Some(Overflow::Scroll));
    assert!(s.background_gradient.is_some());
    let border = s.border.expect("border assembled from width + color");
    assert_eq!(border.width, 2.0);
    assert_eq!(border.color, Color::rgb(17, 17, 17));
    assert_eq!(border.style, BorderStyle::Solid);
    assert_eq!(s.corner_radius, Some(24.0));
    assert_eq!(s.corner_radii, Some(CornerRadii::uniform(12.0)));
    assert!(s.box_shadow.is_some());
    assert_eq!(s.opacity, Some(0.95));
    assert_eq!(s.transform, Some(Transform::translate(12.0, -4.0)));
    assert_eq!(s.backdrop_blur, Some(10.0));
    assert_eq!(s.cursor, Some(CursorShape::Grab));
    assert_eq!(
        s.transition.map(|t| (t.duration_ms, t.easing)),
        Some((180, TransitionEasing::EaseOut))
    );
    assert_eq!(
        s.resolve_for_state(WidgetInteractionState {
            hovered: true,
            ..Default::default()
        })
        .opacity,
        Some(1.0)
    );
    assert_eq!(
        s.resolve_for_state(WidgetInteractionState {
            focused: true,
            ..Default::default()
        })
        .border
        .map(|b| b.color),
        Some(Color::rgb(59, 130, 246))
    );

    // Logical padding mixes cleanly with physical padding without clobbering block sides.
    let logical_box = block().py(8.0).p_start(20.0).p_end(6.0);
    assert_eq!(
        unwrap_style(&logical_box).resolved_padding(LayoutDirection::Ltr),
        Some(Insets::new(8.0, 6.0, 8.0, 20.0))
    );
    assert_eq!(
        unwrap_style(&logical_box).resolved_padding(LayoutDirection::Rtl),
        Some(Insets::new(8.0, 20.0, 8.0, 6.0))
    );

    // Typography modifiers compose cleanly.
    let headline = text("THIS WEEK")
        .text_size(15.0)
        .semibold()
        .italic()
        .mono()
        .color(Color::rgb(17, 17, 17))
        .text_align(TextAlign::Center)
        .line_height(1.4)
        .letter_spacing(0.8)
        .truncate();
    let ts = unwrap_style(&headline);
    assert_eq!(ts.font_size, Some(15.0));
    assert_eq!(ts.font_weight, Some(FontWeight::SemiBold));
    assert_eq!(ts.text_modifiers, Some(TextModifiers::ITALIC));
    assert_eq!(ts.font_family.as_deref(), Some("monospace"));
    assert_eq!(ts.color, Some(Color::rgb(17, 17, 17)));
    assert_eq!(ts.text_align, Some(TextAlign::Center));
    assert_eq!(ts.line_height, Some(1.4));
    assert_eq!(ts.letter_spacing, Some(0.8));
    assert_eq!(ts.text_overflow, Some(TextOverflow::Ellipsis));
    assert_eq!(ts.overflow, Some(Overflow::Clip));
}

#[test]
fn into_widget_node_comp_semantics_and_copy_signal_work_seamlessly() {
    use ironside_core::semantic::SemanticKey;
    use ironside_core::style::CursorShape;
    use ironside_widget::ergonomics::{comp, interactive, keyed_comp};
    use ironside_widget::{Badge, Tone};

    // `comp`, `Interactive`, and `Option<WidgetNode>` embed cleanly via `IntoWidgetNode`.
    let badges_row = row([
        comp(Badge::new("Mon").tone(Tone::Neutral)),
        comp(Badge::new("Tue").tone(Tone::Success)),
    ])
    .gap(6.0);
    match badges_row {
        WidgetNode::Container { children, .. } => assert_eq!(children.len(), 2),
        other => panic!("expected Container, got {other:?}"),
    }

    let interactive_row = row([
        interactive(text("A")).focusable(true),
        interactive(text("B")).focusable(false),
    ]);
    match interactive_row {
        WidgetNode::Container { children, .. } => assert_eq!(children.len(), 2),
        other => panic!("expected Container, got {other:?}"),
    }

    let conditional_col = col([Some(text("Visible")), None]);
    match conditional_col {
        WidgetNode::Container { children, .. } => {
            assert_eq!(children.len(), 2);
            assert!(matches!(children[1], WidgetNode::Empty));
        }
        other => panic!("expected Container, got {other:?}"),
    }

    // `comp`, `keyed_comp`, `id`, `semantic_key`, and `a11y_label` attach metadata cleanly.
    let keyed = keyed_comp("hero-badge", Badge::new("Pro"))
        .semantic_key(SemanticKey::new("today/hero-badge").unwrap())
        .a11y_label("Pro membership badge");
    match keyed {
        WidgetNode::Component {
            key,
            semantic_key,
            semantics,
            ..
        } => {
            assert_eq!(key.as_deref(), Some("hero-badge"));
            assert_eq!(
                semantic_key.as_ref().map(SemanticKey::as_str),
                Some("today/hero-badge")
            );
            let sem = semantics.expect("a11y_label should create WidgetSemantics");
            assert_eq!(sem.key.as_str(), "today/hero-badge");
            assert_eq!(sem.label.as_deref(), Some("Pro membership badge"));
        }
        other => panic!("expected Component, got {other:?}"),
    }

    let id_node = comp(Badge::new("ID")).id("nav/item");
    match id_node {
        WidgetNode::Component {
            key, semantic_key, ..
        } => {
            assert_eq!(key.as_deref(), Some("nav/item"));
            assert_eq!(
                semantic_key.as_ref().map(SemanticKey::as_str),
                Some("nav/item")
            );
        }
        other => panic!("expected Component, got {other:?}"),
    }

    // Copy Signal + fluent on_click preserves inline style and handles clicks without `.clone()`.
    struct CopyCard(Signal<String>);
    impl Component for CopyCard {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let sig = self.0;
            col([
                text(sig.get()).title_md(),
                text("Tap me")
                    .px(12.0)
                    .py(6.0)
                    .bg(Color::rgb(248, 214, 99))
                    .rounded(12.0)
                    .semantic_key(SemanticKey::new("card/tap").unwrap())
                    .a11y_label("Tap card action")
                    .on_click(move || sig.set(String::from("clicked"))),
            ])
            .surface()
            .p(16.0)
            .gap(8.0)
        }
    }

    let label = signal(String::from("initial"));
    let mut rt = Runtime::new();
    let root = rt.mount(CopyCard(label));
    let tree = rt.widget_tree().unwrap();
    let tap_id = tree.get(root).unwrap().children()[1];
    let tap_style = tree.get(tap_id).unwrap().style().unwrap();
    assert_eq!(tap_style.background_color, Some(Color::rgb(248, 214, 99)));
    assert_eq!(tap_style.corner_radius, Some(12.0));
    assert_eq!(tap_style.cursor, Some(CursorShape::Pointer));

    rt.dispatch_pointer(
        Some(tap_id),
        PointerEvent::down(tap_id, (4.0, 4.0), PointerButton::Left),
    )
    .unwrap();
    rt.update();
    assert_eq!(label.get(), "clicked");
}
