//! Taffy-backed Flex/Stack layout engine in logical coordinates, scene building, and injectable text measurement.

mod geometry;
mod hit_test;
mod placement;
mod scene_builder;
mod sync;
mod taffy_map;
mod text;
mod tree;

pub use geometry::{ComputedGeometry, Constraints};
pub use ironside_core::style::{
    FlexAlign, FlexDirection, FlexLayout, GridLayout, GridTrack, LayoutMode, Overflow, Position,
    StackAlign, StackLayout,
};
pub use placement::{Placement, PlacementAlign, PlacementSide, place};
pub use scene_builder::SceneBuilder;
pub use text::{MonospaceTextMeasurer, TextMeasurer, truncate_with_ellipsis};
pub use tree::LayoutTree;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_layout_style_types_match_ironside_style() {
        use std::any::TypeId;

        assert_eq!(
            TypeId::of::<FlexLayout>(),
            TypeId::of::<ironside_core::style::FlexLayout>()
        );
        assert_eq!(
            TypeId::of::<FlexDirection>(),
            TypeId::of::<ironside_core::style::FlexDirection>()
        );
        assert_eq!(
            TypeId::of::<FlexAlign>(),
            TypeId::of::<ironside_core::style::FlexAlign>()
        );
        assert_eq!(
            TypeId::of::<StackLayout>(),
            TypeId::of::<ironside_core::style::StackLayout>()
        );
        assert_eq!(
            TypeId::of::<StackAlign>(),
            TypeId::of::<ironside_core::style::StackAlign>()
        );
        assert_eq!(
            TypeId::of::<LayoutMode>(),
            TypeId::of::<ironside_core::style::LayoutMode>()
        );
        assert_eq!(
            TypeId::of::<Overflow>(),
            TypeId::of::<ironside_core::style::Overflow>()
        );
    }
}
