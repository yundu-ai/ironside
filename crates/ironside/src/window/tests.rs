use ironside_core::style::CursorShape;
use ironside_widget::SystemColorScheme;
use winit::window::{CursorIcon, Theme};

use super::input::{map_cursor_icon, map_winit_theme};

#[test]
fn maps_winit_theme_and_cursor_icons() {
    assert_eq!(map_winit_theme(Theme::Light), SystemColorScheme::Light);
    assert_eq!(map_winit_theme(Theme::Dark), SystemColorScheme::Dark);
    assert_eq!(map_cursor_icon(CursorShape::Pointer), CursorIcon::Pointer);
    assert_eq!(map_cursor_icon(CursorShape::Text), CursorIcon::Text);
}
