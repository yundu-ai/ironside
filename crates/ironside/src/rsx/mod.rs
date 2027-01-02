//! Hygiene-safe declarative `rsx!` macro for the single-crate `ironside` public entry point.
//!
//! Expands XML/JSX-style `<Tag attr={expr}>...</Tag>` trees directly into
//! `$crate::__private::ironside_widget::...` calls so external crates depending solely on
//! `ironside = "0.6.0"` never need a direct `ironside-widget` dependency.

mod attrs;

/// Declaratively constructs a [`ironside_core::component::WidgetNode`] tree using XML/JSX-style
/// syntax with zero runtime overhead and zero direct `ironside-widget` dependency requirement.
#[macro_export]
macro_rules! rsx {
    // ---- End of token stream: finalize Root frame ----
    (@parse [ (Root, [], []) ]) => {
        $crate::__private::ironside_widget::WidgetNode::empty()
    };
    (@parse [ (Root, [], [ node($only:expr) ]) ]) => {
        $only
    };
    (@parse [ (Root, [], [ $($items:tt)* ]) ]) => {{
        let mut __ironside_children: ::std::vec::Vec<$crate::__private::ironside_widget::WidgetNode> =
            ::std::vec::Vec::new();
        $crate::rsx!(@push_children __ironside_children; $($items)*);
        $crate::__private::ironside_widget::WidgetNode::container(__ironside_children)
    }};

    // ---- Closing tag: pop active container frame, build node, append to parent frame ----
    (@parse [ ($tag:ident, [ $($attrs:tt)* ], [ $($children:tt)* ]), ($ptag:ident, [ $($pattrs:tt)* ], [ $($pchildren:tt)* ]) $(, $rest_stack:tt)* ] </ $close:ident > $($tail:tt)*) => {
        $crate::rsx!(
            @parse
            [
                ($ptag, [ $($pattrs)* ], [ $($pchildren)* node($crate::rsx!(@build_container $tag, [ $($attrs)* ], [ $($children)* ])) ])
                $(, $rest_stack)*
            ]
            $($tail)*
        )
    };

    // ---- Opening / self-closing tag ----
    (@parse $stack:tt < $tag:ident $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [], $($tail)*)
    };

    // ---- Dynamic child expression `{expr}` ----
    (@parse [ ($tag:ident, [ $($attrs:tt)* ], [ $($children:tt)* ]) $(, $rest_stack:tt)* ] { $expr:expr } $($tail:tt)*) => {
        $crate::rsx!(
            @parse
            [ ($tag, [ $($attrs)* ], [ $($children)* dyn_expr($expr) ]) $(, $rest_stack)* ]
            $($tail)*
        )
    };

    // ---- Bare string/number literal child ----
    (@parse [ ($tag:ident, [ $($attrs:tt)* ], [ $($children:tt)* ]) $(, $rest_stack:tt)* ] $lit:literal $($tail:tt)*) => {
        $crate::rsx!(
            @parse
            [ ($tag, [ $($attrs)* ], [ $($children)* node($crate::__private::ironside_widget::WidgetNode::text(::std::format!("{}", $lit))) ]) $(, $rest_stack)* ]
            $($tail)*
        )
    };

    // ---- Attribute collection until `/>` or `>` ----
    (@attrs [ ($ptag:ident, [ $($pattrs:tt)* ], [ $($pchildren:tt)* ]) $(, $rest_stack:tt)* ], $tag:ident, [ $($attrs:tt)* ], /> $($tail:tt)*) => {
        $crate::rsx!(
            @parse
            [
                ($ptag, [ $($pattrs)* ], [ $($pchildren)* node($crate::rsx!(@build_self_closing $tag, [ $($attrs)* ])) ])
                $(, $rest_stack)*
            ]
            $($tail)*
        )
    };

    // Opening leaf tag `>` for Text / PrimaryButton / Button / Badge
    (@attrs $stack:tt, Text, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, Text, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, text, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, Text, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, PrimaryButton, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, PrimaryButton, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, primary_button, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, PrimaryButton, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, Button, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, Button, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, button, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, Button, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, Badge, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, Badge, [ $($attrs)* ], [], $($tail)*)
    };
    (@attrs $stack:tt, badge, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, Badge, [ $($attrs)* ], [], $($tail)*)
    };

    // Opening container tag `>`
    (@attrs [ $($stack:tt)* ], $tag:ident, [ $($attrs:tt)* ], > $($tail:tt)*) => {
        $crate::rsx!(@parse [ ($tag, [ $($attrs)* ], []), $($stack)* ] $($tail)*)
    };

    (@attrs $stack:tt, $tag:ident, [ $($attrs:tt)* ], $k1:ident - $k2:ident = { $val:expr } $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [ $($attrs)* kv_hyph($k1, $k2, $val) ], $($tail)*)
    };
    (@attrs $stack:tt, $tag:ident, [ $($attrs:tt)* ], $k1:ident - $k2:ident = $val:literal $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [ $($attrs)* kv_hyph($k1, $k2, $val) ], $($tail)*)
    };
    (@attrs $stack:tt, $tag:ident, [ $($attrs:tt)* ], $k1:ident - $k2:ident $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [ $($attrs)* flag_hyph($k1, $k2) ], $($tail)*)
    };
    (@attrs $stack:tt, $tag:ident, [ $($attrs:tt)* ], $k:ident = { $val:expr } $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [ $($attrs)* kv($k, $val) ], $($tail)*)
    };
    (@attrs $stack:tt, $tag:ident, [ $($attrs:tt)* ], $k:ident = $val:literal $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [ $($attrs)* kv($k, $val) ], $($tail)*)
    };
    (@attrs $stack:tt, $tag:ident, [ $($attrs:tt)* ], $k:ident $($tail:tt)*) => {
        $crate::rsx!(@attrs $stack, $tag, [ $($attrs)* flag($k) ], $($tail)*)
    };

    // ---- Leaf text/button body collection until `</Close>` ----
    (@leaf_body [ ($ptag:ident, [ $($pattrs:tt)* ], [ $($pchildren:tt)* ]) $(, $rest_stack:tt)* ], $tag:ident, [ $($attrs:tt)* ], [ $($parts:tt)* ], </ $close:ident > $($tail:tt)*) => {
        $crate::rsx!(
            @parse
            [
                ($ptag, [ $($pattrs)* ], [ $($pchildren)* node($crate::rsx!(@build_leaf $tag, [ $($attrs)* ], [ $($parts)* ])) ])
                $(, $rest_stack)*
            ]
            $($tail)*
        )
    };
    (@leaf_body $stack:tt, $tag:ident, $attrs:tt, [ $($parts:tt)* ], { $expr:expr } $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, $tag, $attrs, [ $($parts)* part($expr) ], $($tail)*)
    };
    (@leaf_body $stack:tt, $tag:ident, $attrs:tt, [ $($parts:tt)* ], $lit:literal $($tail:tt)*) => {
        $crate::rsx!(@leaf_body $stack, $tag, $attrs, [ $($parts)* part($lit) ], $($tail)*)
    };

    // ---- Children vec builder ----
    (@push_children $vec:ident;) => {};
    (@push_children $vec:ident; node($expr:expr) $($rest:tt)*) => {
        $vec.push($expr);
        $crate::rsx!(@push_children $vec; $($rest)*);
    };
    (@push_children $vec:ident; dyn_expr($expr:expr) $($rest:tt)*) => {
        $crate::__private::ironside_widget::IntoRsxChildren::append_to($expr, &mut $vec);
        $crate::rsx!(@push_children $vec; $($rest)*);
    };

    // ---- Format text parts into a single String ----
    (@format_parts) => {
        ::std::string::String::new()
    };
    (@format_parts part($only:expr)) => {
        ::std::format!("{}", $only)
    };
    (@format_parts $(part($part:expr))+) => {{
        let mut __ironside_buf = ::std::string::String::new();
        $(
            let _ = ::std::fmt::Write::write_fmt(
                &mut __ironside_buf,
                ::std::format_args!("{}", $part),
            );
        )+
        __ironside_buf
    }};

    // ---- Container node builders ----
    (@build_container Col, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn col, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container col, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn col, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container Row, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn row, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container row, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn row, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container Stack, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn stack, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container stack, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn stack, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container Container, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn container, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_container container, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {
        $crate::rsx!(@build_layout_fn container, [ $($attrs)* ], [ $($children)* ])
    };
    (@build_layout_fn $helper:ident, [ $($attrs:tt)* ], [ $($children:tt)* ]) => {{
        let mut __ironside_children: ::std::vec::Vec<$crate::__private::ironside_widget::WidgetNode> =
            ::std::vec::Vec::new();
        $crate::rsx!(@push_children __ironside_children; $($children)*);
        let __ironside_node = $crate::__private::ironside_widget::ergonomics::$helper(__ironside_children);
        $crate::__rsx_apply_attrs!(__ironside_node; $($attrs)*)
    }};

    // ---- Self-closing node builders ----
    (@build_self_closing Spacer, []) => {
        $crate::__private::ironside_widget::spacer()
    };
    (@build_self_closing spacer, []) => {
        $crate::__private::ironside_widget::spacer()
    };
    (@build_self_closing Spacer, [ kv(size, $sz:expr) $($rest:tt)* ]) => {{
        let __ironside_node = $crate::__private::ironside_widget::spacer_px(($sz) as f32);
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};
    (@build_self_closing Empty, []) => {
        $crate::__private::ironside_widget::WidgetNode::empty()
    };
    (@build_self_closing Block, [ $($attrs:tt)* ]) => {{
        let __ironside_node = $crate::__private::ironside_widget::ergonomics::block();
        $crate::__rsx_apply_attrs!(__ironside_node; $($attrs)*)
    }};
    (@build_self_closing Divider, []) => {
        $crate::__private::ironside_widget::WidgetNode::component(
            $crate::__private::ironside_widget::Divider::horizontal()
        )
    };
    (@build_self_closing Divider, [ flag(vertical) $($rest:tt)* ]) => {{
        let __ironside_node = $crate::__private::ironside_widget::WidgetNode::component(
            $crate::__private::ironside_widget::Divider::vertical()
        );
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};
    (@build_self_closing Component, [ kv(value, $comp:expr) $($rest:tt)* ]) => {{
        let __ironside_node = $crate::__private::ironside_widget::WidgetNode::component($comp);
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};
    (@build_self_closing RichText, [ kv(value, $spans:expr) $($rest:tt)* ]) => {{
        let __ironside_node = $crate::__private::ironside_widget::WidgetNode::rich_text($spans);
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};
    (@build_self_closing PrimaryButton, [ $($attrs:tt)* ]) => {
        $crate::rsx!(@build_primary_button "", None, []; $($attrs)*)
    };
    (@build_self_closing Button, [ $($attrs:tt)* ]) => {
        $crate::rsx!(@build_button "", []; $($attrs)*)
    };
    (@build_self_closing Badge, [ $($attrs:tt)* ]) => {
        $crate::rsx!(@build_badge "", []; $($attrs)*)
    };
    (@build_self_closing Col, [ $($attrs:tt)* ]) => {
        $crate::rsx!(@build_container Col, [ $($attrs)* ], [])
    };
    (@build_self_closing Row, [ $($attrs:tt)* ]) => {
        $crate::rsx!(@build_container Row, [ $($attrs)* ], [])
    };

    // ---- Leaf builders ----
    (@build_leaf Text, [ $($attrs:tt)* ], [ $($parts:tt)* ]) => {{
        let __ironside_node = $crate::__private::ironside_widget::WidgetNode::text(
            $crate::rsx!(@format_parts $($parts)*)
        );
        $crate::__rsx_apply_attrs!(__ironside_node; $($attrs)*)
    }};
    (@build_leaf PrimaryButton, [ $($attrs:tt)* ], [ $($parts:tt)* ]) => {
        $crate::rsx!(@build_primary_button $crate::rsx!(@format_parts $($parts)*), None, []; $($attrs)*)
    };
    (@build_leaf Button, [ $($attrs:tt)* ], [ $($parts:tt)* ]) => {
        $crate::rsx!(@build_button $crate::rsx!(@format_parts $($parts)*), []; $($attrs)*)
    };
    (@build_leaf Badge, [ $($attrs:tt)* ], [ $($parts:tt)* ]) => {
        $crate::rsx!(@build_badge $crate::rsx!(@format_parts $($parts)*), []; $($attrs)*)
    };

    // PrimaryButton attribute extraction
    (@build_primary_button $label:expr, $cb:tt, [ $($rest:tt)* ]; kv(label, $l:expr) $($tail:tt)*) => {
        $crate::rsx!(@build_primary_button $l, $cb, [ $($rest)* ]; $($tail)*)
    };
    (@build_primary_button $label:expr, $cb:tt, [ $($rest:tt)* ]; kv(on_click, $h:expr) $($tail:tt)*) => {
        $crate::rsx!(@build_primary_button $label, ($h), [ $($rest)* ]; $($tail)*)
    };
    (@build_primary_button $label:expr, $cb:tt, [ $($rest:tt)* ]; kv_hyph(on, click, $h:expr) $($tail:tt)*) => {
        $crate::rsx!(@build_primary_button $label, ($h), [ $($rest)* ]; $($tail)*)
    };
    (@build_primary_button $label:expr, $cb:tt, [ $($rest:tt)* ]; $kind:ident ( $($inner:tt)* ) $($tail:tt)*) => {
        $crate::rsx!(@build_primary_button $label, $cb, [ $($rest)* $kind($($inner)*) ]; $($tail)*)
    };
    (@build_primary_button $label:expr, None, [ $($rest:tt)* ];) => {{
        let __ironside_node = $crate::__private::ironside_widget::primary_button($label, || {});
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};
    (@build_primary_button $label:expr, ($h:expr), [ $($rest:tt)* ];) => {{
        let __ironside_node = $crate::__private::ironside_widget::primary_button($label, $h);
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};

    // Button attribute extraction
    (@build_button $label:expr, [ $($rest:tt)* ]; $($tail:tt)*) => {{
        let mut __ironside_btn = $crate::__private::ironside_widget::Button::new($label);
        $crate::rsx!(@build_button_step __ironside_btn, [ $($rest)* ]; $($tail)*)
    }};
    (@build_button_step $btn:ident, [ $($rest:tt)* ]; kv(on_click, $h:expr) $($tail:tt)*) => {{
        $btn = $btn.on_click($h);
        $crate::rsx!(@build_button_step $btn, [ $($rest)* ]; $($tail)*)
    }};
    (@build_button_step $btn:ident, [ $($rest:tt)* ]; kv_hyph(on, click, $h:expr) $($tail:tt)*) => {{
        $btn = $btn.on_click($h);
        $crate::rsx!(@build_button_step $btn, [ $($rest)* ]; $($tail)*)
    }};
    (@build_button_step $btn:ident, [ $($rest:tt)* ]; kv(disabled, $d:expr) $($tail:tt)*) => {{
        $btn = $btn.disabled($d);
        $crate::rsx!(@build_button_step $btn, [ $($rest)* ]; $($tail)*)
    }};
    (@build_button_step $btn:ident, [ $($rest:tt)* ]; flag(disabled) $($tail:tt)*) => {{
        $btn = $btn.disabled(true);
        $crate::rsx!(@build_button_step $btn, [ $($rest)* ]; $($tail)*)
    }};
    (@build_button_step $btn:ident, [ $($rest:tt)* ]; kv(semantic_key, $k:expr) $($tail:tt)*) => {{
        $btn = $btn.semantic_key($k);
        $crate::rsx!(@build_button_step $btn, [ $($rest)* ]; $($tail)*)
    }};
    (@build_button_step $btn:ident, [ $($rest:tt)* ]; $kind:ident ( $($inner:tt)* ) $($tail:tt)*) => {
        $crate::rsx!(@build_button_step $btn, [ $($rest)* $kind($($inner)*) ]; $($tail)*)
    };
    (@build_button_step $btn:ident, [ $($rest:tt)* ];) => {{
        let __ironside_node = $crate::__private::ironside_widget::WidgetNode::component($btn);
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};

    // Badge builder
    (@build_badge $label:expr, [ $($rest:tt)* ]; $($tail:tt)*) => {{
        let mut __ironside_badge = $crate::__private::ironside_widget::Badge::new($label);
        $crate::rsx!(@build_badge_step __ironside_badge, [ $($rest)* ]; $($tail)*)
    }};
    (@build_badge_step $badge:ident, [ $($rest:tt)* ]; kv(tone, $t:expr) $($tail:tt)*) => {{
        $badge = $badge.tone($t);
        $crate::rsx!(@build_badge_step $badge, [ $($rest)* ]; $($tail)*)
    }};
    (@build_badge_step $badge:ident, [ $($rest:tt)* ]; $kind:ident ( $($inner:tt)* ) $($tail:tt)*) => {
        $crate::rsx!(@build_badge_step $badge, [ $($rest)* $kind($($inner)*) ]; $($tail)*)
    };
    (@build_badge_step $badge:ident, [ $($rest:tt)* ];) => {{
        let __ironside_node = $crate::__private::ironside_widget::WidgetNode::component($badge);
        $crate::__rsx_apply_attrs!(__ironside_node; $($rest)*)
    }};

    // Public entry point (must remain last so `@...` internal arms match first).
    ($($tokens:tt)*) => {
        $crate::rsx!(@parse [ (Root, [], []) ] $($tokens)*)
    };
}
