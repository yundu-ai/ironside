//! Built-in Ironside layout & content primitive elements and tag dispatch.

use proc_macro2::TokenStream;
use quote::quote;
use rstml::node::{Infallible, KeyedAttribute, Node, NodeElement, NodeName};

use super::RsxErrors;
use super::attrs::{
    apply_node_attrs, collect_keyed_attrs, normalize_name, require_attr_value, require_f32_value,
};
use super::children::{
    block_tokens, expand_children_vec, expand_single_node, expand_text_content, reject_children,
};
use super::controls::{
    expand_badge, expand_button, expand_component_host, expand_custom_component, expand_divider,
    expand_primary_button,
};

/// Expands an XML/JSX `<Tag ...>...</Tag>` element into a `WidgetNode` expression.
pub(crate) fn expand_element(el: &NodeElement<Infallible>, errors: &mut RsxErrors) -> TokenStream {
    let name = el.name();
    match name {
        NodeName::Block(block) => {
            errors.push_spanned(
                block,
                "dynamic `{...}` tag names are not supported in `rsx!`; embed dynamic nodes directly as `{expr}`",
            );
            quote! { ::ironside_widget::WidgetNode::empty() }
        }
        NodeName::Path(path) => {
            let attrs = collect_keyed_attrs(el.attributes(), errors);
            if path.qself.is_none() && path.path.segments.len() == 1 {
                let ident_str = path.path.segments[0].ident.to_string();
                if let Some(expanded) = try_expand_builtin(&ident_str, el, &attrs, errors) {
                    return expanded;
                }
                if ident_str.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return expand_custom_component(path, el, &attrs, errors);
                }
                errors.push_spanned(
                    path,
                    format!(
                        "unknown `rsx!` element `<{ident_str}>`; expected a built-in element (`Col`, `Row`, `Stack`, `Grid`, `Container`, `Block`, `Spacer`, `Empty`, `Text`, `RichText`, `Image`, `VectorGraphic`, `Overlay`, `Placeholder`, `PrimaryButton`, `Button`, `Badge`, `Divider`, `Component`) or a PascalCase `Component` struct"
                    ),
                );
                quote! { ::ironside_widget::WidgetNode::empty() }
            } else {
                expand_custom_component(path, el, &attrs, errors)
            }
        }
        NodeName::Punctuated(_) => {
            let attrs = collect_keyed_attrs(el.attributes(), errors);
            if let Some(norm) = normalize_name(name)
                && let Some(expanded) = try_expand_builtin(&norm, el, &attrs, errors)
            {
                return expanded;
            }
            errors.push_spanned(
                name,
                format!("unknown hyphenated `rsx!` element `<{name}>`"),
            );
            quote! { ::ironside_widget::WidgetNode::empty() }
        }
    }
}

fn try_expand_builtin(
    raw_name: &str,
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> Option<TokenStream> {
    match raw_name {
        "Col" | "col" => Some(expand_layout_container("col", attrs, &el.children, errors)),
        "Row" | "row" => Some(expand_layout_container("row", attrs, &el.children, errors)),
        "Stack" | "stack" => Some(expand_layout_container(
            "stack",
            attrs,
            &el.children,
            errors,
        )),
        "Container" | "container" => Some(expand_layout_container(
            "container",
            attrs,
            &el.children,
            errors,
        )),
        "Grid" | "grid" => Some(expand_grid(attrs, &el.children, errors)),
        "Block" | "block" => {
            reject_children(raw_name, &el.children, errors);
            Some(apply_node_attrs(
                quote! { ::ironside_widget::ergonomics::block() },
                attrs,
                errors,
            ))
        }
        "Spacer" | "spacer" => Some(expand_spacer(raw_name, attrs, &el.children, errors)),
        "Empty" | "empty" => {
            reject_children(raw_name, &el.children, errors);
            if !attrs.is_empty() {
                errors.push_spanned(attrs[0], "`<Empty />` does not accept attributes");
            }
            Some(quote! { ::ironside_widget::WidgetNode::empty() })
        }
        "Text" | "text" => Some(expand_text(el, attrs, errors)),
        "RichText" | "rich_text" => Some(expand_single_value_leaf(
            el,
            attrs,
            "value",
            |val| quote! { ::ironside_widget::WidgetNode::rich_text(#val) },
            errors,
        )),
        "Image" | "image" => Some(expand_image(raw_name, el, attrs, errors)),
        "VectorGraphic" | "vector_graphic" => Some(expand_single_value_leaf(
            el,
            attrs,
            "value",
            |val| quote! { ::ironside_widget::WidgetNode::vector_graphic(#val) },
            errors,
        )),
        "Overlay" | "overlay" => Some(expand_overlay(el, attrs, errors)),
        "Placeholder" | "placeholder" => Some(expand_placeholder(el, attrs, errors)),
        "PrimaryButton" | "primary_button" => Some(expand_primary_button(el, attrs, errors)),
        "Button" | "button" => Some(expand_button(el, attrs, errors)),
        "Badge" | "badge" => Some(expand_badge(el, attrs, errors)),
        "Divider" | "divider" => Some(expand_divider(raw_name, attrs, &el.children, errors)),
        "Component" | "component" => Some(expand_component_host(el, attrs, errors)),
        _ => None,
    }
}

fn expand_layout_container(
    helper: &str,
    attrs: &[&KeyedAttribute],
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) -> TokenStream {
    let children_vec = expand_children_vec(children, errors);
    let helper_ident = quote::format_ident!("{}", helper);
    let base = quote! { ::ironside_widget::ergonomics::#helper_ident(#children_vec) };
    apply_node_attrs(base, attrs, errors)
}

fn expand_grid(
    attrs: &[&KeyedAttribute],
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut cols: Option<TokenStream> = None;
    let mut tracks: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        match normalize_name(&attr.key).as_deref() {
            Some("cols") => cols = require_attr_value(attr, errors),
            Some("tracks") => tracks = require_attr_value(attr, errors),
            _ => rest.push(attr),
        }
    }

    let children_vec = expand_children_vec(children, errors);
    let base = match (cols, tracks) {
        (Some(c), None) => quote! { ::ironside_widget::ergonomics::grid_cols(#c, #children_vec) },
        (None, Some(t)) => quote! { ::ironside_widget::ergonomics::grid(#t, #children_vec) },
        (Some(_), Some(_)) => {
            errors.push_spanned(
                attrs[0],
                "`<Grid>` accepts either `cols` or `tracks`, not both",
            );
            quote! { ::ironside_widget::ergonomics::container(#children_vec) }
        }
        (None, None) => quote! { ::ironside_widget::ergonomics::container(#children_vec) },
    };
    apply_node_attrs(base, &rest, errors)
}

fn expand_spacer(
    tag_name: &str,
    attrs: &[&KeyedAttribute],
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) -> TokenStream {
    reject_children(tag_name, children, errors);
    let mut size: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        if normalize_name(&attr.key).as_deref() == Some("size") {
            size = require_f32_value(attr, errors);
        } else {
            rest.push(attr);
        }
    }

    let base = match size {
        Some(sz) => quote! { ::ironside_widget::spacer_px(#sz) },
        None => quote! { ::ironside_widget::spacer() },
    };
    apply_node_attrs(base, &rest, errors)
}

fn expand_text(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let (value_attr, rest) = take_named_attr(attrs, "value", errors);
    let child_text = expand_text_content(&el.children, errors);
    let content = match (value_attr, child_text) {
        (Some(v), None) | (None, Some(v)) => v,
        (Some(_), Some(_)) => {
            errors.push_spanned(
                el.name(),
                "`<Text>` cannot specify both a `value` attribute and text children",
            );
            quote! { "" }
        }
        (None, None) => quote! { "" },
    };
    let base = quote! { ::ironside_widget::WidgetNode::text(#content) };
    apply_node_attrs(base, &rest, errors)
}

fn expand_single_value_leaf(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    attr_name: &str,
    ctor: impl FnOnce(TokenStream) -> TokenStream,
    errors: &mut RsxErrors,
) -> TokenStream {
    let (value_attr, rest) = take_named_attr(attrs, attr_name, errors);
    let meaningful: Vec<&Node<Infallible>> = el
        .children
        .iter()
        .filter(|n| !matches!(n, Node::Comment(_)))
        .collect();
    let child_expr = match meaningful.as_slice() {
        [] => None,
        [Node::Block(b)] => Some(block_tokens(b)),
        _ => {
            errors.push_spanned(
                el.name(),
                format!(
                    "`<{}>` expects either `{attr_name}={{expr}}` or a single `{{expr}}` child",
                    el.name()
                ),
            );
            None
        }
    };

    let val = match (value_attr, child_expr) {
        (Some(v), None) | (None, Some(v)) => v,
        (Some(_), Some(_)) => {
            errors.push_spanned(
                el.name(),
                format!(
                    "`<{}>` cannot specify both `{attr_name}` and a child expression",
                    el.name()
                ),
            );
            return quote! { ::ironside_widget::WidgetNode::empty() };
        }
        (None, None) => {
            errors.push_spanned(
                el.name(),
                format!(
                    "`<{}>` requires `{attr_name}={{expr}}` or a `{{expr}}` child",
                    el.name()
                ),
            );
            return quote! { ::ironside_widget::WidgetNode::empty() };
        }
    };

    apply_node_attrs(ctor(val), &rest, errors)
}

fn expand_image(
    tag_name: &str,
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    reject_children(tag_name, &el.children, errors);
    let mut id: Option<TokenStream> = None;
    let mut alt: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        match normalize_name(&attr.key).as_deref() {
            Some("id") => id = require_attr_value(attr, errors),
            Some("alt") => alt = require_attr_value(attr, errors),
            _ => rest.push(attr),
        }
    }

    let Some(id_expr) = id else {
        errors.push_spanned(el.name(), "`<Image>` requires an `id={...}` attribute");
        return quote! { ::ironside_widget::WidgetNode::empty() };
    };

    let base = match alt {
        Some(alt_expr) => {
            quote! { ::ironside_widget::WidgetNode::image_with_alt(#id_expr, #alt_expr) }
        }
        None => quote! { ::ironside_widget::WidgetNode::image(#id_expr) },
    };
    apply_node_attrs(base, &rest, errors)
}

fn expand_overlay(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let (spec, rest) = take_named_attr(attrs, "spec", errors);
    let Some(spec_expr) = spec else {
        errors.push_spanned(el.name(), "`<Overlay>` requires a `spec={...}` attribute");
        return quote! { ::ironside_widget::WidgetNode::empty() };
    };

    let meaningful: Vec<&Node<Infallible>> = el
        .children
        .iter()
        .filter(|n| !matches!(n, Node::Comment(_)))
        .collect();
    let child_ts = match meaningful.as_slice() {
        [single] => expand_single_node(single, errors),
        [] => {
            errors.push_spanned(el.name(), "`<Overlay>` requires a child element");
            quote! { ::ironside_widget::WidgetNode::empty() }
        }
        _ => {
            let vec_ts = expand_children_vec(&el.children, errors);
            quote! { ::ironside_widget::WidgetNode::container(#vec_ts) }
        }
    };

    let base = quote! { ::ironside_widget::WidgetNode::overlay(#spec_expr, #child_ts) };
    apply_node_attrs(base, &rest, errors)
}

fn expand_placeholder(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let (label_attr, rest) = take_named_attr(attrs, "label", errors);
    let child_text = expand_text_content(&el.children, errors);
    let label = match (label_attr, child_text) {
        (Some(v), None) | (None, Some(v)) => v,
        (Some(_), Some(_)) => {
            errors.push_spanned(
                el.name(),
                "`<Placeholder>` cannot specify both `label` and text children",
            );
            quote! { "" }
        }
        (None, None) => quote! { "" },
    };
    let base = quote! { ::ironside_widget::WidgetNode::placeholder(#label) };
    apply_node_attrs(base, &rest, errors)
}

fn take_named_attr<'a>(
    attrs: &[&'a KeyedAttribute],
    target: &str,
    errors: &mut RsxErrors,
) -> (Option<TokenStream>, Vec<&'a KeyedAttribute>) {
    let mut found = None;
    let mut rest = Vec::with_capacity(attrs.len());
    for &attr in attrs {
        if normalize_name(&attr.key).as_deref() == Some(target) {
            found = require_attr_value(attr, errors);
        } else {
            rest.push(attr);
        }
    }
    (found, rest)
}
