//! Internal attribute-application rules for [`crate::rsx!`].

#[doc(hidden)]
#[macro_export]
macro_rules! __rsx_apply_attrs {
    ($node:expr;) => {
        $node
    };
    // Hyphenated flags
    ($node:expr; flag_hyph(items, center) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::items_center($node); $($rest)*)
    };
    ($node:expr; flag_hyph(items, start) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::items_start($node); $($rest)*)
    };
    ($node:expr; flag_hyph(items, end) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::items_end($node); $($rest)*)
    };
    ($node:expr; flag_hyph(items, stretch) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::items_stretch($node); $($rest)*)
    };
    ($node:expr; flag_hyph(justify, center) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::justify_center($node); $($rest)*)
    };
    ($node:expr; flag_hyph(justify, between) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::justify_between($node); $($rest)*)
    };
    ($node:expr; flag_hyph(justify, start) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::justify_start($node); $($rest)*)
    };
    ($node:expr; flag_hyph(justify, end) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::justify_end($node); $($rest)*)
    };
    ($node:expr; flag_hyph(title, md) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::title_md($node); $($rest)*)
    };
    ($node:expr; flag_hyph(w, full) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::w_full($node); $($rest)*)
    };
    ($node:expr; flag_hyph(h, full) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::h_full($node); $($rest)*)
    };
    ($node:expr; flag_hyph(flex, wrap) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::flex_wrap($node); $($rest)*)
    };
    ($node:expr; flag_hyph(overflow, hidden) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::overflow_hidden($node); $($rest)*)
    };
    ($node:expr; flag_hyph(scroll, y) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::scroll_y($node); $($rest)*)
    };
    ($node:expr; flag_hyph(scroll, x) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::scroll_x($node); $($rest)*)
    };
    ($node:expr; flag_hyph(cursor, pointer) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::cursor_pointer($node); $($rest)*)
    };

    // Hyphenated key=val attributes
    ($node:expr; kv_hyph(font, size, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::font_size($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv_hyph(text, size, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::text_size($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv_hyph(text, color, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::text_color($node, $v); $($rest)*)
    };
    ($node:expr; kv_hyph(min, w, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::min_w($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv_hyph(min, h, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::min_h($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv_hyph(max, w, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::max_w($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv_hyph(max, h, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::max_h($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv_hyph(on, click, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::on_click($node, $v); $($rest)*)
    };
    ($node:expr; kv_hyph(semantic, key, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::semantic_key($node, $v); $($rest)*)
    };
    ($node:expr; kv_hyph(a11y, label, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::a11y_label($node, $v); $($rest)*)
    };

    // Numeric f32 key=val attributes
    ($node:expr; kv(p, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::p($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(px, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::px($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(py, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::py($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(pt, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::pt($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(pr, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::pr($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(pb, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::pb($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(pl, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::pl($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(m, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::m($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(mx, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::mx($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(my, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::my($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(gap, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::gap($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(row_gap, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::row_gap($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(col_gap, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::col_gap($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(w, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::w($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(h, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::h($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(min_w, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::min_w($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(min_h, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::min_h($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(max_w, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::max_w($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(max_h, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::max_h($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(rounded, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::rounded($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(opacity, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::opacity($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(font_size, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::font_size($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(text_size, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::text_size($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(grow, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::grow($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(shrink, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::shrink($node, ($v) as f32); $($rest)*)
    };
    ($node:expr; kv(style, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::style_with($node, $v); $($rest)*)
    };
    ($node:expr; kv(size, ($w:expr, $h:expr)) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::size($node, ($w) as f32, ($h) as f32); $($rest)*)
    };
    ($node:expr; kv(border, ($w:expr, $c:expr)) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::border($node, ($w) as f32, $c); $($rest)*)
    };

    // Generic fallback to `StyledNode::$method`
    ($node:expr; flag($method:ident) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::$method($node); $($rest)*)
    };
    ($node:expr; kv($method:ident, $v:expr) $($rest:tt)*) => {
        $crate::__rsx_apply_attrs!($crate::__private::ironside_widget::StyledNode::$method($node, $v); $($rest)*)
    };
}
