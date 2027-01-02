use std::sync::Arc;

use ironside_core::component::{Key, Modifiers};
use ironside_core::text::{TextEditor, TextLayoutEngine, with_scoped_text_layout_engine};
use ironside_engine::runtime::{Keymap, Runtime};
use ironside_reactivity::signal;
use ironside_widget::{TextInput, TextInputMode};

use crate::{
    MAX_LOGICAL_PX_ERROR, ProportionalTestLayoutEngine, dispatch_click, dispatch_drag, dispatch_key,
};

#[test]
fn text_input_click_hit_and_drag_selection_proportional_cjk_emoji_within_one_px() {
    let engine: Arc<dyn TextLayoutEngine> = Arc::new(ProportionalTestLayoutEngine);
    with_scoped_text_layout_engine(engine, || {
        let text = "iiWW世界👨‍👩‍👧‍👦end";
        let editor = signal(TextEditor::with_text(text));
        let input = TextInput::new(editor)
            .width(360.0)
            .font_size(14.0)
            .keymap(Keymap::for_platform(false));
        let probe = input.clone();

        let mut rt = Runtime::new();
        let root = rt.mount(input);
        rt.set_focus(Some(root)).unwrap();
        rt.update();

        // Content origin inside TextInput is (PADDING_X + BORDER_WIDTH, PADDING_Y + BORDER_WIDTH) = (11, 7).
        let (origin_x, origin_y) = (11.0_f32, 7.0_f32);
        let para = probe.shaped_paragraph();
        let line = &para.lines()[0];
        let mid_y = origin_y + 0.5 * (line.top + line.bottom);

        let clusters: Vec<_> = line
            .runs
            .iter()
            .flat_map(|r| r.clusters.iter().copied())
            .collect();
        assert!(!clusters.is_empty());

        for c in &clusters {
            // Click left half of cluster -> lands on c.byte_start with <= 1.0px caret accuracy.
            let left_x = origin_x + c.x_start + c.width() * 0.25;
            dispatch_click(&mut rt, root, (left_x, mid_y));
            assert_eq!(
                editor.get().cursor_position,
                c.byte_start,
                "left click on cluster {c:?}"
            );
            assert!(
                (probe.caret_rect().rect.x - c.x_start).abs() <= MAX_LOGICAL_PX_ERROR,
                "caret_rect.x {:.2} vs x_start {:.2}",
                probe.caret_rect().rect.x,
                c.x_start
            );

            // Click right half of cluster -> lands on c.byte_end with <= 1.0px caret accuracy.
            let right_x = origin_x + c.x_end - c.width() * 0.25;
            dispatch_click(&mut rt, root, (right_x, mid_y));
            assert_eq!(
                editor.get().cursor_position,
                c.byte_end,
                "right click on cluster {c:?}"
            );
            assert!(
                (probe.caret_rect().rect.x - c.x_end).abs() <= MAX_LOGICAL_PX_ERROR,
                "caret_rect.x {:.2} vs x_end {:.2}",
                probe.caret_rect().rect.x,
                c.x_end
            );
        }

        // Drag across "WW世界👨‍👩‍👧‍👦".
        let ww_start = text.find("WW").unwrap();
        let emoji_end = text.find("end").unwrap();
        let start_cluster = clusters.iter().find(|c| c.byte_start == ww_start).unwrap();
        let end_cluster = clusters.iter().find(|c| c.byte_end == emoji_end).unwrap();

        dispatch_drag(
            &mut rt,
            root,
            (origin_x + start_cluster.x_start + 1.0, mid_y),
            (origin_x + end_cluster.x_end - 1.0, mid_y),
        );
        assert_eq!(editor.get().selected_text(), Some("WW世界👨‍👩‍👧‍👦"));

        let sel_rects = probe.selection_rects();
        assert_eq!(sel_rects.len(), 1);
        assert!((sel_rects[0].rect.x - start_cluster.x_start).abs() <= MAX_LOGICAL_PX_ERROR);
        assert!(
            ((sel_rects[0].rect.x + sel_rects[0].rect.width) - end_cluster.x_end).abs()
                <= MAX_LOGICAL_PX_ERROR
        );
    });
}

#[test]
fn text_input_single_line_horizontal_scroll_uses_real_glyph_widths() {
    let engine: Arc<dyn TextLayoutEngine> = Arc::new(ProportionalTestLayoutEngine);
    with_scoped_text_layout_engine(engine, || {
        // Width 120 -> inner_width = 120 - 22 = 98px.
        // 14 narrow 'i's = 63px <= 98px (no scroll); 8 wide 'W's = 144px > 98px (must scroll!).
        let narrow_ed = signal(TextEditor::with_text("iiiiiiiiiiiiii"));
        let narrow_input = TextInput::new(narrow_ed).width(120.0);
        let narrow_probe = narrow_input.clone();
        let mut rt_narrow = Runtime::new();
        let root_narrow = rt_narrow.mount(narrow_input);
        rt_narrow.set_focus(Some(root_narrow)).unwrap();
        dispatch_key(&mut rt_narrow, root_narrow, Key::End, Modifiers::default());
        assert_eq!(
            narrow_probe.scroll_x_chars(),
            0,
            "14 narrow 'i' glyphs (63px) fit inside 98px without scrolling"
        );

        let wide_ed = signal(TextEditor::with_text("WWWWWWWW"));
        let wide_input = TextInput::new(wide_ed).width(120.0);
        let wide_probe = wide_input.clone();
        let mut rt_wide = Runtime::new();
        let root_wide = rt_wide.mount(wide_input);
        rt_wide.set_focus(Some(root_wide)).unwrap();
        dispatch_key(&mut rt_wide, root_wide, Key::End, Modifiers::default());
        let scroll = wide_probe.scroll_x_chars();
        assert!(
            scroll > 0,
            "8 wide 'W' glyphs (144px) must scroll inside 98px viewport"
        );

        // Clicking the center of the 2nd visible 'W' in the scrolled viewport hits exact byte.
        let click_x = 11.0 + 18.0 + 18.0 * 0.25; // left half of visible char #1
        dispatch_click(&mut rt_wide, root_wide, (click_x, 15.0));
        assert_eq!(wide_ed.get().cursor_position, scroll + 1);
    });
}

#[test]
fn text_input_multiline_arrow_up_down_preserves_visual_x_across_proportional_lines() {
    let engine: Arc<dyn TextLayoutEngine> = Arc::new(ProportionalTestLayoutEngine);
    with_scoped_text_layout_engine(engine, || {
        let text = "WWWWWW\niiiiiiiiiiii\nW\nWWWWWW";
        let editor = signal(TextEditor::with_text(text));
        let input = TextInput::new(editor)
            .mode(TextInputMode::MultiLine)
            .width(300.0)
            .height(140.0)
            .keymap(Keymap::for_platform(false));
        let probe = input.clone();

        let mut rt = Runtime::new();
        let root = rt.mount(input);
        rt.set_focus(Some(root)).unwrap();
        rt.update();

        // Click after 2nd 'W' on line 0 -> visual x = 36.0px (byte 2).
        dispatch_click(&mut rt, root, (11.0 + 36.0 - 2.0, 7.0 + 10.0));
        assert_eq!(editor.get().cursor_position, 2);
        assert!((probe.caret_rect().rect.x - 36.0).abs() <= MAX_LOGICAL_PX_ERROR);

        // ArrowDown onto "iiiiiiiiiiii": 36.0px / 4.5px = 8th 'i' (col 8, NOT char col 2!).
        dispatch_key(&mut rt, root, Key::ArrowDown, Modifiers::default());
        let line1_start = "WWWWWW\n".len();
        assert_eq!(editor.get().cursor_position, line1_start + 8);
        assert!((probe.caret_rect().rect.x - 36.0).abs() <= MAX_LOGICAL_PX_ERROR);

        // ArrowDown onto short line "W" clamps to end of line 2 while preserving preferred_x = 36.0.
        dispatch_key(&mut rt, root, Key::ArrowDown, Modifiers::default());
        let line2_end = "WWWWWW\niiiiiiiiiiii\nW".len();
        assert_eq!(editor.get().cursor_position, line2_end);

        // ArrowDown onto line 3 ("WWWWWW") jumps right back to visual x = 36.0px (after 2nd 'W')!
        dispatch_key(&mut rt, root, Key::ArrowDown, Modifiers::default());
        let line3_start = "WWWWWW\niiiiiiiiiiii\nW\n".len();
        assert_eq!(editor.get().cursor_position, line3_start + 2);
        assert!((probe.caret_rect().rect.x - 36.0).abs() <= MAX_LOGICAL_PX_ERROR);

        // Shift+ArrowUp extends selection up onto line 2 cleanly.
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        dispatch_key(&mut rt, root, Key::ArrowUp, shift);
        assert_eq!(editor.get().selected_text(), Some("\nWW"));
    });
}
