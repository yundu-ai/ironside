use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::semantic::SemanticKey;
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_reactivity::Signal;

use super::{MediaKind, MediaPicker, NativeAdSlot, SearchBar};

#[test]
fn search_bar_toggles_native_and_builds_cleanly() {
    let ed = Signal::new(TextEditor::new());
    let bar = SearchBar::new(ed)
        .placeholder("Search dishes...")
        .clear_label("Clear")
        .semantic_key(SemanticKey::new("test/search").expect("valid key"))
        .native();
    assert!(bar.is_native());

    let mut ctx = BuildContext::new(WidgetId::new(1));
    let node = bar.build(&mut ctx);
    match node {
        WidgetNode::Container { children, .. } => assert_eq!(children.len(), 1),
        _ => panic!("expected container"),
    }
}

#[test]
fn native_ad_slot_preserves_fallback_and_island_metadata() {
    let slot = NativeAdSlot::new("recipe_feed", || WidgetNode::text("House Ad Fallback")).native();
    assert!(slot.is_native());
    assert_eq!(slot.placement_id(), "recipe_feed");

    let mut ctx = BuildContext::new(WidgetId::new(2));
    let node = slot.build(&mut ctx);
    match node {
        WidgetNode::Container {
            children,
            semantics,
            ..
        } => {
            assert_eq!(children.len(), 1);
            let sem = semantics.expect("ad slot semantics");
            assert_eq!(
                sem.value.as_deref(),
                Some("island=native_ad_slot;placement=recipe_feed")
            );
        }
        _ => panic!("expected container"),
    }
}

#[test]
fn media_picker_marks_native_island_and_accept_kind() {
    let triggered = Arc::new(AtomicBool::new(false));
    let flag = triggered.clone();
    let picker = MediaPicker::new("Scan Photo")
        .accept(MediaKind::CameraOrPhotos)
        .on_trigger(move || flag.store(true, Ordering::SeqCst))
        .native();
    assert!(picker.is_native());

    let mut ctx = BuildContext::new(WidgetId::new(3));
    let node = picker.build(&mut ctx);
    match node {
        WidgetNode::Container { semantics, .. } => {
            let sem = semantics.expect("media picker semantics");
            assert_eq!(
                sem.value.as_deref(),
                Some("island=media_picker;accept=camera_or_photos")
            );
        }
        _ => panic!("expected container"),
    }
}
