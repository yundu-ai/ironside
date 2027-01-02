use super::tty::{is_ctrl_c, is_escape, translate_input_for_inline_bounds, write_diff_frame};
use super::{TerminalApp, TerminalHostConfig, TerminalInput, TerminalViewportMode};
use crate::color::{ANSI_BSU, ANSI_ESU, TerminalColorMode};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_engine::runtime::{Key, Modifiers, PointerButton};

struct BlankApp;
impl Component for BlankApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text("Hi")
    }
}

#[test]
fn exit_key_predicates_distinguish_ctrl_c_and_escape() {
    let esc = TerminalInput::Key {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    };
    let ctrl_c = TerminalInput::Key {
        key: Key::Character("c".into()),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    };
    let ctrl_shift_c = TerminalInput::Key {
        key: Key::Character("C".into()),
        modifiers: Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::default()
        },
    };
    let plain_c = TerminalInput::Key {
        key: Key::Character("c".into()),
        modifiers: Modifiers::default(),
    };

    assert!(is_escape(&esc));
    assert!(!is_ctrl_c(&esc));
    assert!(is_ctrl_c(&ctrl_c));
    assert!(is_ctrl_c(&ctrl_shift_c));
    assert!(!is_ctrl_c(&plain_c));
    assert!(!is_escape(&plain_c));
}

#[test]
fn write_diff_frame_wraps_synchronized_output_and_skips_unchanged_frames() {
    let mut app = TerminalApp::new(BlankApp, 4, 2, TerminalColorMode::TrueColor);
    let cfg = TerminalHostConfig::default();

    let mut first = Vec::new();
    write_diff_frame(&mut first, &mut app, 0, cfg).unwrap();
    let first_str = String::from_utf8(first).unwrap();
    assert!(first_str.starts_with(ANSI_BSU));
    assert!(first_str.ends_with(ANSI_ESU));
    assert!(first_str.contains("\x1b[1;1H"));
    assert!(first_str.contains("Hi"));

    // Second flush with zero changes writes zero bytes.
    let mut second = Vec::new();
    write_diff_frame(&mut second, &mut app, 0, cfg).unwrap();
    assert!(second.is_empty());
}

#[test]
fn inline_viewport_ignores_out_of_bounds_mouse_events_and_translates_in_bounds() {
    let viewport = TerminalViewportMode::Inline { height: 5 };
    let mut origin = 10u16;
    let mut height = 5u16;

    // Rows above origin_row (< 10) must be ignored, NOT mapped to row 0.
    for row in [0u16, 4, 9] {
        assert_eq!(
            translate_input_for_inline_bounds(
                TerminalInput::Click {
                    col: 3,
                    row,
                    button: PointerButton::Left,
                },
                &mut origin,
                &mut height,
                viewport,
            ),
            None
        );
        assert_eq!(
            translate_input_for_inline_bounds(
                TerminalInput::PointerMove { col: 3, row },
                &mut origin,
                &mut height,
                viewport,
            ),
            None
        );
        assert_eq!(
            translate_input_for_inline_bounds(
                TerminalInput::Scroll {
                    col: 3,
                    row,
                    delta_y: -1,
                },
                &mut origin,
                &mut height,
                viewport,
            ),
            None
        );
    }

    // Rows at or below origin_row + viewport_rows (>= 15) must also be ignored.
    for row in [15u16, 16, u16::MAX] {
        assert_eq!(
            translate_input_for_inline_bounds(
                TerminalInput::PointerUp {
                    col: 2,
                    row,
                    button: PointerButton::Left,
                },
                &mut origin,
                &mut height,
                viewport,
            ),
            None
        );
        assert_eq!(
            translate_input_for_inline_bounds(
                TerminalInput::ModifiedClick {
                    col: 2,
                    row,
                    button: PointerButton::Left,
                    modifiers: Modifiers {
                        shift: true,
                        ..Modifiers::default()
                    },
                },
                &mut origin,
                &mut height,
                viewport,
            ),
            None
        );
        assert_eq!(
            translate_input_for_inline_bounds(
                TerminalInput::ScrollHorizontal {
                    col: 2,
                    row,
                    delta_x: 1,
                },
                &mut origin,
                &mut height,
                viewport,
            ),
            None
        );
    }

    // In-bounds rows [10, 15) map cleanly into [0, 5).
    assert_eq!(
        translate_input_for_inline_bounds(
            TerminalInput::Click {
                col: 7,
                row: 10,
                button: PointerButton::Left,
            },
            &mut origin,
            &mut height,
            viewport,
        ),
        Some(TerminalInput::Click {
            col: 7,
            row: 0,
            button: PointerButton::Left,
        })
    );
    assert_eq!(
        translate_input_for_inline_bounds(
            TerminalInput::Scroll {
                col: 1,
                row: 14,
                delta_y: 1,
            },
            &mut origin,
            &mut height,
            viewport,
        ),
        Some(TerminalInput::Scroll {
            col: 1,
            row: 4,
            delta_y: 1,
        })
    );

    // Resize updates origin/height and passes through clamped height.
    assert_eq!(
        translate_input_for_inline_bounds(
            TerminalInput::Resize { cols: 80, rows: 12 },
            &mut origin,
            &mut height,
            viewport,
        ),
        Some(TerminalInput::Resize { cols: 80, rows: 5 })
    );
    assert_eq!(origin, 7);
    assert_eq!(height, 5);

    // AlternateScreen passes all mouse coordinates unchanged.
    assert_eq!(
        translate_input_for_inline_bounds(
            TerminalInput::Click {
                col: 2,
                row: 0,
                button: PointerButton::Left,
            },
            &mut origin,
            &mut height,
            TerminalViewportMode::AlternateScreen,
        ),
        Some(TerminalInput::Click {
            col: 2,
            row: 0,
            button: PointerButton::Left,
        })
    );
}
