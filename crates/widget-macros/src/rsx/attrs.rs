//! Attribute normalization and expansion onto `StyledNode`, `WidgetNode`, and `Interactive`.

use proc_macro2::TokenStream;
use quote::{ToTokens, format_ident, quote};
use rstml::node::{
    KVAttributeValue, KeyedAttribute, KeyedAttributeValue, NodeAttribute, NodeName,
    NodeNameFragment,
};
use syn::{Expr, Lit, Stmt, UnOp};

use super::RsxErrors;

/// Extracts keyed attributes from a tag, recording errors for unsupported bare block attributes.
pub(crate) fn collect_keyed_attrs<'a>(
    attrs: &'a [NodeAttribute],
    errors: &mut RsxErrors,
) -> Vec<&'a KeyedAttribute> {
    let mut out = Vec::with_capacity(attrs.len());
    for attr in attrs {
        match attr {
            NodeAttribute::Attribute(keyed) => out.push(keyed),
            NodeAttribute::Block(block) => {
                errors.push_spanned(
                    block,
                    "bare `{...}` attribute blocks are not supported in `rsx!`; pass named attributes such as `style={expr}`",
                );
            }
        }
    }
    out
}

/// Normalizes an identifier or hyphenated attribute name (e.g. `items-center` -> `items_center`).
pub(crate) fn normalize_name(name: &NodeName) -> Option<String> {
    match name {
        NodeName::Path(path) if path.path.segments.len() == 1 && path.qself.is_none() => {
            Some(path.path.segments[0].ident.to_string())
        }
        NodeName::Punctuated(punct) => {
            let mut out = String::new();
            for pair in punct.pairs() {
                match pair.value() {
                    NodeNameFragment::Ident(id) => out.push_str(&id.to_string()),
                    NodeNameFragment::Literal(lit) => out.push_str(&lit.to_string()),
                    NodeNameFragment::Empty => return None,
                }
                if let Some(p) = pair.punct() {
                    if p.as_char() == '-' {
                        out.push('_');
                    } else {
                        return None;
                    }
                }
            }
            Some(out)
        }
        _ => None,
    }
}

/// Extracts an attribute's value tokens, returning `None` for bare flag attributes.
///
/// Single-expression JSX blocks (`attr={expr}`) are unwrapped to `expr` so callers never hit
/// `rustc`'s `unused_braces` lint, while multi-statement blocks and invalid recovery blocks are
/// preserved verbatim for `rust-analyzer` completions.
pub(crate) fn attr_value_tokens(
    attr: &KeyedAttribute,
    errors: &mut RsxErrors,
) -> Option<TokenStream> {
    match &attr.possible_value {
        KeyedAttributeValue::None => None,
        KeyedAttributeValue::Value(val) => match &val.value {
            KVAttributeValue::Expr(expr) => Some(unwrap_single_expr_block(expr).to_token_stream()),
            KVAttributeValue::InvalidBraced(invalid) => Some(invalid.to_token_stream()),
        },
        KeyedAttributeValue::Binding(binding) => {
            errors.push_spanned(
                binding,
                "function-binding attributes are not supported in `rsx!`; pass a closure value such as `on_click={move || ...}`",
            );
            None
        }
    }
}

/// Extracts a required attribute value, reporting a clear error if written as a bare flag.
pub(crate) fn require_attr_value(
    attr: &KeyedAttribute,
    errors: &mut RsxErrors,
) -> Option<TokenStream> {
    match &attr.possible_value {
        KeyedAttributeValue::None => {
            errors.push_spanned(
                &attr.key,
                format!("attribute `{}` requires a value", attr.key),
            );
            None
        }
        _ => attr_value_tokens(attr, errors),
    }
}

/// Extracts a required `f32`-compatible value, coercing unsuffixed integer literals like `p={20}`.
pub(crate) fn require_f32_value(
    attr: &KeyedAttribute,
    errors: &mut RsxErrors,
) -> Option<TokenStream> {
    match &attr.possible_value {
        KeyedAttributeValue::None => {
            errors.push_spanned(
                &attr.key,
                format!("attribute `{}` requires a numeric value", attr.key),
            );
            None
        }
        KeyedAttributeValue::Value(val) => match &val.value {
            KVAttributeValue::Expr(expr) => Some(coerce_f32_expr(expr)),
            KVAttributeValue::InvalidBraced(invalid) => Some(invalid.to_token_stream()),
        },
        KeyedAttributeValue::Binding(binding) => {
            errors.push_spanned(
                binding,
                "function-binding attributes are not supported in `rsx!`",
            );
            None
        }
    }
}

/// Coerces unsuffixed integer literals (including single-expression `{20}` and `{-4}`) to `f32`.
pub(crate) fn coerce_f32_expr(expr: &Expr) -> TokenStream {
    let inner = unwrap_single_expr_block(expr);
    if is_unsuffixed_int_expr(inner) {
        quote! { ((#inner) as f32) }
    } else {
        inner.to_token_stream()
    }
}

pub(crate) fn unwrap_single_expr_block(expr: &Expr) -> &Expr {
    if let Expr::Block(eb) = expr
        && eb.attrs.is_empty()
        && eb.label.is_none()
        && eb.block.stmts.len() == 1
        && let Stmt::Expr(inner, None) = &eb.block.stmts[0]
    {
        return unwrap_single_expr_block(inner);
    }
    expr
}

fn is_unsuffixed_int_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Lit(lit) => matches!(&lit.lit, Lit::Int(i) if i.suffix().is_empty()),
        Expr::Unary(un) if matches!(un.op, UnOp::Neg(_)) => is_unsuffixed_int_expr(&un.expr),
        _ => false,
    }
}

/// Applies standard `StyledNode`, semantic, and interaction attributes onto a `WidgetNode`.
pub(crate) fn apply_node_attrs(
    mut expr: TokenStream,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut interactive_calls: Vec<TokenStream> = Vec::new();
    let mut has_on_click = false;
    let mut has_explicit_cursor = false;

    for attr in attrs {
        let Some(name) = normalize_name(&attr.key) else {
            errors.push_spanned(
                &attr.key,
                format!("unsupported `rsx!` attribute name `{}`", attr.key),
            );
            continue;
        };

        match name.as_str() {
            "style" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    expr = quote! { ::ironside_widget::StyledNode::style_with(#expr, #val) };
                }
            }
            "semantics" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    expr = quote! { (#expr).semantics(#val) };
                }
            }
            "on_click" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    has_on_click = true;
                    interactive_calls.push(quote! { .on_click(#val) });
                }
            }
            "on_event" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    interactive_calls.push(quote! { .on_event(#val) });
                }
            }
            "focusable" => match &attr.possible_value {
                KeyedAttributeValue::None => {
                    interactive_calls.push(quote! { .focusable(true) });
                }
                _ => {
                    if let Some(val) = attr_value_tokens(attr, errors) {
                        interactive_calls.push(quote! { .focusable(#val) });
                    }
                }
            },
            "size" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    expr = quote! {{
                        let (__ironside_w, __ironside_h) = #val;
                        ::ironside_widget::StyledNode::size(
                            #expr,
                            __ironside_w as f32,
                            __ironside_h as f32,
                        )
                    }};
                }
            }
            "border" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    expr = quote! {{
                        let (__ironside_bw, __ironside_bc) = #val;
                        ::ironside_widget::StyledNode::border(#expr, __ironside_bw as f32, __ironside_bc)
                    }};
                }
            }
            "transition" => {
                if let Some(val) = require_attr_value(attr, errors) {
                    expr = quote! {{
                        let (__ironside_ms, __ironside_ease) = #val;
                        ::ironside_widget::StyledNode::transition(#expr, __ironside_ms, __ironside_ease)
                    }};
                }
            }
            other if is_flag_method(other) => {
                if other == "cursor_pointer" {
                    has_explicit_cursor = true;
                }
                let method = format_ident!("{}", other);
                match &attr.possible_value {
                    KeyedAttributeValue::None => {
                        expr = quote! { ::ironside_widget::StyledNode::#method(#expr) };
                    }
                    _ => {
                        if let Some(val) = attr_value_tokens(attr, errors) {
                            expr = quote! {{
                                let __ironside_node = #expr;
                                if #val {
                                    ::ironside_widget::StyledNode::#method(__ironside_node)
                                } else {
                                    __ironside_node
                                }
                            }};
                        }
                    }
                }
            }
            other if is_f32_method(other) => {
                let method = format_ident!("{}", other);
                if let Some(val) = require_f32_value(attr, errors) {
                    expr = quote! { ::ironside_widget::StyledNode::#method(#expr, #val) };
                }
            }
            other if is_value_method(other) => {
                if other == "cursor" {
                    has_explicit_cursor = true;
                }
                let method = format_ident!("{}", other);
                if let Some(val) = require_attr_value(attr, errors) {
                    expr = quote! { ::ironside_widget::StyledNode::#method(#expr, #val) };
                }
            }
            other => {
                errors.push_spanned(
                    &attr.key,
                    format!(
                        "unknown `rsx!` attribute `{other}`; expected a `StyledNode` modifier (`p`, `gap`, `bg`, `surface`, `items_center`, ...), `style`, `semantics`, `semantic_key`, `a11y_label`, `id`, `on_click`, `on_event`, or `focusable`"
                    ),
                );
            }
        }
    }

    if has_on_click && !has_explicit_cursor {
        expr = quote! { ::ironside_widget::StyledNode::cursor_pointer(#expr) };
    }

    if !interactive_calls.is_empty() {
        expr = quote! {
            ::ironside_widget::Interactive::new(#expr)
                #(#interactive_calls)*
                .into_node()
        };
    }

    expr
}

fn is_flag_method(name: &str) -> bool {
    matches!(
        name,
        "flex_row"
            | "flex_col"
            | "flex_wrap"
            | "justify_start"
            | "justify_between"
            | "justify_around"
            | "justify_evenly"
            | "justify_center"
            | "justify_end"
            | "items_center"
            | "items_start"
            | "items_end"
            | "items_stretch"
            | "stack"
            | "w_full"
            | "h_full"
            | "full"
            | "mx_auto"
            | "relative"
            | "absolute"
            | "overflow_hidden"
            | "scroll_y"
            | "scroll_x"
            | "cursor_pointer"
            | "bold"
            | "semibold"
            | "medium"
            | "italic"
            | "underline"
            | "strikethrough"
            | "mono"
            | "truncate"
            | "surface"
            | "panel"
            | "title_md"
            | "body"
            | "muted"
    )
}

fn is_f32_method(name: &str) -> bool {
    matches!(
        name,
        "gap"
            | "row_gap"
            | "col_gap"
            | "grow"
            | "shrink"
            | "basis"
            | "w"
            | "h"
            | "w_pct"
            | "h_pct"
            | "min_w"
            | "min_h"
            | "max_w"
            | "max_h"
            | "aspect_ratio"
            | "p"
            | "px"
            | "py"
            | "pt"
            | "pr"
            | "pb"
            | "pl"
            | "p_start"
            | "p_end"
            | "m"
            | "mx"
            | "my"
            | "mt"
            | "mr"
            | "mb"
            | "ml"
            | "m_start"
            | "m_end"
            | "inset_all"
            | "top"
            | "right"
            | "bottom"
            | "left"
            | "rounded"
            | "border_width"
            | "opacity"
            | "backdrop_blur"
            | "text_size"
            | "font_size"
            | "line_height"
            | "letter_spacing"
    )
}

fn is_value_method(name: &str) -> bool {
    matches!(
        name,
        "justify"
            | "items"
            | "grid_cols"
            | "grid_tracks"
            | "grid_col_span"
            | "grid_row_span"
            | "stack_align"
            | "flex_wrap_mode"
            | "self_align"
            | "direction"
            | "p_insets"
            | "m_insets"
            | "m_auto"
            | "inset"
            | "z"
            | "overflow"
            | "overflow_x"
            | "overflow_y"
            | "bg"
            | "gradient"
            | "radial_gradient"
            | "color"
            | "text_color"
            | "rounded_corners"
            | "border_color"
            | "border_sides"
            | "shadow"
            | "inset_shadow"
            | "transform"
            | "cursor"
            | "font_weight"
            | "font_family"
            | "text_align"
            | "text_overflow"
            | "on_hover_bg"
            | "hover_style"
            | "focus_style"
            | "press_style"
            | "disabled_style"
            | "transition_spec"
            | "semantic_key"
            | "a11y_label"
            | "id"
    )
}
