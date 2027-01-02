use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, OverlaySpec, PointerButton, PointerEvent,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, Size};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::ImageId;
use ironside_core::semantic::{SemanticKey, SemanticRole, VectorGraphicData};
use ironside_core::style::{Color, CursorShape, FlexAlign, FlexDirection, GridTrack, LayoutMode};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};
use ironside_widget::{Badge, StyledNode, Tone, col, primary_button, row, rsx, spacer, text};

struct RsxCounter(Signal<usize>);

impl Component for RsxCounter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>
                        "Increment"
                    </PrimaryButton>
                </Row>
                <Text muted>"Hello, Ironside! Pure-native light & dark UI."</Text>
            </Col>
        }
    }
}

struct FluentCounter(Signal<usize>);

impl Component for FluentCounter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        col([
            row([
                text(format!("Count: {}", count.get())).title_md(),
                spacer(),
                primary_button("Increment", count.updater(|n| *n += 1)),
            ])
            .items_center()
            .gap(12.0),
            text("Hello, Ironside! Pure-native light & dark UI.").muted(),
        ])
        .surface()
        .p(20.0)
        .gap(12.0)
    }
}

#[test]
fn rsx_produces_identical_widget_and_semantic_tree_to_fluent_builders() {
    let rsx_sig = signal(3usize);
    let fluent_sig = signal(3usize);

    let mut rt_rsx = Runtime::new();
    rt_rsx.mount(RsxCounter(rsx_sig));

    let mut rt_fluent = Runtime::new();
    rt_fluent.mount(FluentCounter(fluent_sig));

    assert_eq!(rt_rsx.widget_tree(), rt_fluent.widget_tree());
    assert_eq!(
        rt_rsx
            .project_semantic_tree(SemanticKey::new("root").unwrap(), "Root")
            .unwrap(),
        rt_fluent
            .project_semantic_tree(SemanticKey::new("root").unwrap(), "Root")
            .unwrap()
    );
}

#[test]
fn rsx_interactive_counter_handles_clicks_and_updates_signal() {
    let count = signal(0usize);
    let mut rt = Runtime::new();
    let root = rt.mount(RsxCounter(count));

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::tight(Size::new(420.0, 140.0)),
        &MonospaceTextMeasurer::default(),
    );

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
fn rsx_supports_conditionals_lists_fragments_comments_and_raw_text() {
    let show_banner = true;
    let hidden = false;
    let items = ["Alpha", "Beta", "Gamma"];

    let node = rsx! {
        <Col gap={8}>
            <!-- "banner section" -->
            {show_banner.then(|| rsx! { <Text bold>"Banner"</Text> })}
            {hidden.then(|| rsx! { <Text>"Never Rendered"</Text> })}
            <>
                <Text>Raw Unquoted Text</Text>
                <Spacer size={6} />
            </>
            {items
                .iter()
                .map(|item| rsx! { <Text>{*item}</Text> })
                .collect::<Vec<_>>()}
        </Col>
    };

    match node {
        WidgetNode::Container { children, .. } => {
            // 1 banner + 0 hidden (no Empty placeholder) + 2 flattened fragment items + 3 list items
            assert_eq!(children.len(), 6);
            assert!(matches!(
                &children[0],
                WidgetNode::Text { text, .. } if text == "Banner"
            ));
            assert!(matches!(
                &children[1],
                WidgetNode::Text { text, .. } if text == "Raw Unquoted Text"
            ));
            assert!(matches!(
                &children[5],
                WidgetNode::Text { text, .. } if text == "Gamma"
            ));
        }
        other => panic!("expected Container, got {other:?}"),
    }
}

#[test]
fn rsx_supports_all_builtin_primitives_controls_and_modifiers() {
    let clicks = Rc::new(Cell::new(0usize));
    let clicks_cb = Rc::clone(&clicks);
    let vg = Arc::new(VectorGraphicData {
        title: "icon".into(),
        description: None,
        view_box: [0.0, 0.0, 16.0, 16.0],
        primitives: Vec::new(),
    });
    let active = true;
    let inactive = false;

    let node = rsx! {
        <Stack p={12} rounded={10} bg={Color::rgb(12, 16, 24)}>
            <Grid cols={3} row-gap={6} col-gap={10}>
                <Block size={(40, 20)} bg={Color::rgb(255, 0, 0)} />
                <RichText value={vec![TextSpan::plain("Rich")]} />
                <Image id={ImageId::new(7)} alt="Hero" />
                <VectorGraphic value={vg} />
                <Placeholder>"Loading..."</Placeholder>
                <Empty />
                <Divider />
                <Divider vertical />
                <Badge tone={Tone::Success}>"Online"</Badge>
                <Button
                    disabled={false}
                    semantic_key={SemanticKey::new("actions/save").unwrap()}
                    on_click={move || clicks_cb.set(clicks_cb.get() + 1)}
                >
                    "Save"
                </Button>
                <Component key="custom-badge" value={Badge::new("Hosted")} p={4} />
                <Overlay spec={OverlaySpec::popover()}>
                    <Text bold={active} italic={inactive} font-size={16}>"Popover"</Text>
                </Overlay>
            </Grid>
        </Stack>
    };

    let WidgetNode::Container {
        style, children, ..
    } = node
    else {
        panic!("expected Stack container");
    };
    let s = style.expect("Stack style");
    assert!(matches!(s.layout, Some(LayoutMode::Stack(_))));
    assert_eq!(s.padding, Some(Insets::all(12.0)));
    assert_eq!(s.corner_radius, Some(10.0));

    let WidgetNode::Container {
        style: grid_style,
        children: grid_children,
        ..
    } = &children[0]
    else {
        panic!("expected Grid container");
    };
    assert_eq!(grid_children.len(), 12);
    match &grid_style.as_ref().unwrap().layout {
        Some(LayoutMode::Grid(g)) => {
            assert_eq!(g.columns, vec![GridTrack::Fr(1.0); 3]);
            assert_eq!(g.row_gap, 6.0);
            assert_eq!(g.column_gap, 10.0);
        }
        other => panic!("expected Grid layout, got {other:?}"),
    }
    assert!(matches!(
        &grid_children[10],
        WidgetNode::Component { key: Some(k), .. } if k == "custom-badge"
    ));
}

mod custom_views {
    use super::*;

    pub struct InfoCard {
        pub title: String,
        pub featured: bool,
        pub children: RefCell<Vec<WidgetNode>>,
    }

    impl Component for InfoCard {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            rsx! {
                <Col panel p={14} gap={6}>
                    <Row justify-between items-center>
                        <Text bold={self.featured}>{self.title.clone()}</Text>
                    </Row>
                    {self.children.take()}
                </Col>
            }
        }
    }
}

struct TagPill {
    label: &'static str,
}

impl Component for TagPill {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        rsx! { <Text muted>{self.label}</Text> }
    }
}

#[test]
fn rsx_supports_custom_pascal_case_and_path_component_structs() {
    let tree_node = rsx! {
        <custom_views::InfoCard key="card-1" title={"Architecture".to_string()} featured>
            <TagPill label="Rust" />
            <TagPill key="pill-2" label="Native" />
        </custom_views::InfoCard>
    };

    match &tree_node {
        WidgetNode::Component { key, .. } => assert_eq!(key.as_deref(), Some("card-1")),
        other => panic!("expected Component node, got {other:?}"),
    }

    struct Host(RefCell<Option<WidgetNode>>);
    impl Component for Host {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            self.0.borrow_mut().take().unwrap_or_else(WidgetNode::empty)
        }
    }

    let mut rt = Runtime::new();
    let root = rt.mount(Host(RefCell::new(Some(tree_node))));
    let wtree = rt.widget_tree().unwrap();
    // Host wraps the mounted InfoCard component root, whose Col contains Header Row + 2 TagPills.
    let card_root = wtree.get(root).unwrap().children()[0];
    let card_children = wtree.get(card_root).unwrap().children();
    assert_eq!(card_children.len(), 3);
    assert!(matches!(
        wtree.get(card_children[1]).unwrap().kind(),
        ironside_core::widget::WidgetKind::Text(t) if t == "Rust"
    ));
    assert!(matches!(
        wtree.get(card_children[2]).unwrap().kind(),
        ironside_core::widget::WidgetKind::Text(t) if t == "Native"
    ));
}

#[test]
fn rsx_scopes_events_focus_and_semantics_to_target_node() {
    let clicks = Rc::new(Cell::new(0usize));
    let events = Rc::new(Cell::new(0usize));

    struct EventPage {
        clicks: Rc<Cell<usize>>,
        events: Rc<Cell<usize>>,
    }

    impl Component for EventPage {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let clicks = Rc::clone(&self.clicks);
            let events = Rc::clone(&self.events);
            let sem = WidgetSemantics::new(
                SemanticKey::new("page/tap-target").unwrap(),
                SemanticRole::Button,
            )
            .with_label("Tap Target");

            rsx! {
                <Row justify_between items_center gap={8}>
                    <Text
                        semantics={sem}
                        focusable
                        on-click={move || clicks.set(clicks.get() + 1)}
                        on-event={move |ev| {
                            if matches!(ev, Event::Pointer(_)) {
                                events.set(events.get() + 1);
                            }
                            EventPropagation::Continue
                        }}
                    >
                        "Tap"
                    </Text>
                </Row>
            }
        }
    }

    let mut rt = Runtime::new();
    let root = rt.mount(EventPage {
        clicks: Rc::clone(&clicks),
        events: Rc::clone(&events),
    });

    let tree = rt.widget_tree().unwrap();
    let row_style = tree.get(root).unwrap().style().unwrap();
    assert!(matches!(
        &row_style.layout,
        Some(LayoutMode::Flex(f))
            if f.direction == FlexDirection::Row
                && f.main_align == FlexAlign::SpaceBetween
                && f.cross_align == FlexAlign::Center
    ));

    let tap_id = tree.get(root).unwrap().children()[0];
    assert_eq!(
        tree.get(tap_id).unwrap().style().unwrap().cursor,
        Some(CursorShape::Pointer)
    );
    assert!(rt.is_focusable(tap_id));
    assert!(!rt.is_focusable(root));

    rt.dispatch_pointer(
        Some(tap_id),
        PointerEvent::down(tap_id, (2.0, 2.0), PointerButton::Left),
    )
    .unwrap();
    assert_eq!(clicks.get(), 1);
    assert_eq!(events.get(), 1);
}
