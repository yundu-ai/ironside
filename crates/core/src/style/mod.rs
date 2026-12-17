//! Typed layout and visual style definitions.

mod color;
mod layout;
#[allow(clippy::module_inception)]
mod style;

pub use crate::geometry::{Insets, Transform};
pub use color::Color;
pub use layout::{
    FlexAlign, FlexDirection, FlexLayout, GridLayout, GridTrack, LayoutMode, Overflow, Position,
    StackAlign, StackLayout,
};
pub use style::{
    Border, BorderSides, BorderStyle, BoxShadow, CornerRadii, CursorShape, FontWeight,
    LinearGradient, StateStyle, Style, TextOverflow, WidgetInteractionState,
};

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use super::*;

    #[test]
    fn test_style_merge_covers_layout_and_visual_fields() {
        let base = Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            position: None,
            inset: None,
            width: Some(100.0),
            height: Some(40.0),
            min_width: Some(50.0),
            min_height: Some(20.0),
            max_width: Some(200.0),
            max_height: Some(80.0),
            flex_grow: Some(0.0),
            flex_shrink: Some(1.0),
            padding: Some(Insets::all(4.0)),
            margin: Some(Insets::horizontal(8.0)),
            overflow: Some(Overflow::Visible),
            background_color: Some(Color::rgb(255, 0, 0)),
            background_gradient: None,
            color: Some(Color::white()),
            font_family: None,
            font_size: Some(14.0),
            font_weight: Some(FontWeight::Normal),
            line_height: None,
            letter_spacing: None,
            text_overflow: None,
            cursor: None,
            border: Some(Border {
                width: 1.0,
                color: Color::black(),
                style: BorderStyle::Solid,
            }),
            border_sides: None,
            corner_radius: Some(4.0),
            corner_radii: None,
            box_shadow: None,
            opacity: Some(1.0),
            transform: Some(Transform::translate(1.0, 2.0)),
            states: None,
        };

        let override_style = Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            })),
            position: Some(Position::Absolute),
            inset: Some(Insets::new(Some(4.0), None, None, Some(8.0))),
            width: None,
            height: Some(60.0),
            min_width: None,
            min_height: Some(30.0),
            max_width: Some(300.0),
            max_height: None,
            flex_grow: Some(2.0),
            flex_shrink: None,
            padding: None,
            margin: Some(Insets::vertical(12.0)),
            overflow: Some(Overflow::Clip),
            background_color: None,
            background_gradient: None,
            color: Some(Color::black()),
            font_family: Some("monospace".into()),
            font_size: None,
            font_weight: Some(FontWeight::Bold),
            line_height: Some(1.4),
            letter_spacing: Some(0.5),
            text_overflow: Some(TextOverflow::Ellipsis),
            cursor: Some(CursorShape::Pointer),
            border: None,
            border_sides: None,
            corner_radius: Some(8.0),
            corner_radii: None,
            box_shadow: None,
            opacity: Some(0.5),
            transform: Some(Transform::rotate(0.5)),
            states: None,
        };

        let merged = base.merge(&override_style);
        assert_eq!(
            merged.layout,
            Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            }))
        );
        assert_eq!(merged.width, Some(100.0));
        assert_eq!(merged.height, Some(60.0));
        assert_eq!(merged.min_width, Some(50.0));
        assert_eq!(merged.min_height, Some(30.0));
        assert_eq!(merged.max_width, Some(300.0));
        assert_eq!(merged.max_height, Some(80.0));
        assert_eq!(merged.flex_grow, Some(2.0));
        assert_eq!(merged.flex_shrink, Some(1.0));
        assert_eq!(merged.padding, Some(Insets::all(4.0)));
        assert_eq!(merged.margin, Some(Insets::vertical(12.0)));
        assert_eq!(merged.overflow, Some(Overflow::Clip));
        assert_eq!(merged.background_color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(merged.color, Some(Color::black()));
        assert_eq!(merged.font_size, Some(14.0));
        assert_eq!(merged.font_weight, Some(FontWeight::Bold));
        assert_eq!(merged.border, base.border);
        assert_eq!(merged.corner_radius, Some(8.0));
        assert_eq!(merged.opacity, Some(0.5));
        assert_eq!(merged.transform, Some(Transform::rotate(0.5)));
    }

    #[test]
    fn test_color_presets_and_layout_defaults() {
        assert_eq!(Color::black(), Color::rgba(0, 0, 0, 255));
        assert_eq!(Color::white(), Color::rgba(255, 255, 255, 255));
        assert_eq!(Color::transparent(), Color::rgba(0, 0, 0, 0));

        assert_eq!(FlexLayout::row().direction, FlexDirection::Row);
        assert_eq!(FlexLayout::column().direction, FlexDirection::Column);
        assert_eq!(
            LayoutMode::default(),
            LayoutMode::Flex(FlexLayout::column())
        );
        assert_eq!(StackLayout::new().align, StackAlign::TopStart);
        assert_eq!(Overflow::default(), Overflow::Visible);
    }

    #[test]
    fn test_geometry_types_are_reexported_identically() {
        assert_eq!(
            TypeId::of::<Insets<f32>>(),
            TypeId::of::<crate::geometry::Insets<f32>>()
        );
        assert_eq!(
            TypeId::of::<Transform>(),
            TypeId::of::<crate::geometry::Transform>()
        );
    }
}
