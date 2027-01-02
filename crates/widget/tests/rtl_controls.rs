use ironside_core::component::{Key, Modifiers, PointerButton, PointerEvent};
use ironside_core::geometry::Size;
use ironside_core::style::LayoutDirection;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::signal;
use ironside_widget::Slider;

#[test]
fn rtl_slider_mirrors_pointer_drag_and_arrow_keys() {
    let val = signal(50.0_f32);
    let mut rt = Runtime::new();
    let root = rt.mount(
        Slider::new(val, 0.0, 100.0)
            .step(10.0)
            .width(200.0)
            .direction(LayoutDirection::Rtl),
    );
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::tight(Size::new(200.0, 20.0)),
        &MonospaceTextMeasurer::default(),
    );

    rt.set_focus(Some(root)).unwrap();
    // In RTL, ArrowLeft increases value and ArrowRight decreases value.
    rt.dispatch_keyboard_with_layout(&layout, Key::ArrowLeft, Modifiers::default())
        .unwrap();
    assert_eq!(val.get(), 60.0);
    rt.dispatch_keyboard_with_layout(&layout, Key::ArrowRight, Modifiers::default())
        .unwrap();
    assert_eq!(val.get(), 50.0);

    // Clicking near the physical left edge (x=20 / 200 -> 0.1) maps to 1.0 - 0.1 = 0.9 => 90.0 in RTL.
    let mut ev = PointerEvent::down(root, (20.0, 7.0), PointerButton::Left);
    ev.local_position = Some((20.0, 7.0));
    rt.dispatch_pointer(Some(root), ev).unwrap();
    assert_eq!(val.get(), 90.0);
}
