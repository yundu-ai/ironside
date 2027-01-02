//! Built-in high-frequency Ironside control tags (`PrimaryButton`, `Button`, `Badge`, `Divider`),
//! generic `<Component>` host, and custom PascalCase/path `Component` struct tags.

use proc_macro2::TokenStream;
use quote::quote;
use rstml::node::{Infallible, KeyedAttribute, KeyedAttributeValue, Node, NodeElement, NodeName};

use super::RsxErrors;
use super::attrs::{apply_node_attrs, attr_value_tokens, normalize_name, require_attr_value};
use super::children::{block_tokens, expand_children_vec, expand_text_content, reject_children};

pub(crate) fn expand_primary_button(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut label_attr: Option<TokenStream> = None;
    let mut on_click: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        match normalize_name(&attr.key).as_deref() {
            Some("label") => label_attr = require_attr_value(attr, errors),
            Some("on_click") => on_click = require_attr_value(attr, errors),
            _ => rest.push(attr),
        }
    }

    let label = resolve_required_label("PrimaryButton", el, label_attr, errors);
    let handler = on_click.unwrap_or_else(|| quote! { || {} });
    let base = quote! { ::ironside_widget::primary_button(#label, #handler) };
    apply_node_attrs(base, &rest, errors)
}

pub(crate) fn expand_button(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut label_attr: Option<TokenStream> = None;
    let mut on_click: Option<TokenStream> = None;
    let mut disabled: Option<TokenStream> = None;
    let mut semantic_key: Option<TokenStream> = None;
    let mut btn_style: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        match normalize_name(&attr.key).as_deref() {
            Some("label") => label_attr = require_attr_value(attr, errors),
            Some("on_click") => on_click = require_attr_value(attr, errors),
            Some("disabled") => {
                disabled = match &attr.possible_value {
                    KeyedAttributeValue::None => Some(quote! { true }),
                    _ => attr_value_tokens(attr, errors),
                };
            }
            Some("semantic_key") => semantic_key = require_attr_value(attr, errors),
            Some("style") => btn_style = require_attr_value(attr, errors),
            _ => rest.push(attr),
        }
    }

    let label = resolve_required_label("Button", el, label_attr, errors);
    let mut btn = quote! { ::ironside_widget::Button::new(#label) };
    if let Some(d) = disabled {
        btn = quote! { (#btn).disabled(#d) };
    }
    if let Some(cb) = on_click {
        btn = quote! { (#btn).on_click(#cb) };
    }
    if let Some(st) = btn_style {
        btn = quote! { (#btn).style(#st) };
    }
    if let Some(sk) = semantic_key {
        btn = quote! { (#btn).semantic_key(#sk) };
    }

    let base = quote! { ::ironside_widget::WidgetNode::component(#btn) };
    apply_node_attrs(base, &rest, errors)
}

pub(crate) fn expand_badge(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut label_attr: Option<TokenStream> = None;
    let mut tone: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        match normalize_name(&attr.key).as_deref() {
            Some("label") => label_attr = require_attr_value(attr, errors),
            Some("tone") => tone = require_attr_value(attr, errors),
            _ => rest.push(attr),
        }
    }

    let label = resolve_required_label("Badge", el, label_attr, errors);
    let mut badge = quote! { ::ironside_widget::Badge::new(#label) };
    if let Some(t) = tone {
        badge = quote! { (#badge).tone(#t) };
    }
    let base = quote! { ::ironside_widget::WidgetNode::component(#badge) };
    apply_node_attrs(base, &rest, errors)
}

pub(crate) fn expand_divider(
    tag_name: &str,
    attrs: &[&KeyedAttribute],
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) -> TokenStream {
    reject_children(tag_name, children, errors);
    let mut vertical: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        if normalize_name(&attr.key).as_deref() == Some("vertical") {
            vertical = match &attr.possible_value {
                KeyedAttributeValue::None => Some(quote! { true }),
                _ => attr_value_tokens(attr, errors),
            };
        } else {
            rest.push(attr);
        }
    }

    let divider = match vertical {
        Some(v) => quote! {
            if #v {
                ::ironside_widget::Divider::vertical()
            } else {
                ::ironside_widget::Divider::horizontal()
            }
        },
        None => quote! { ::ironside_widget::Divider::horizontal() },
    };
    let base = quote! { ::ironside_widget::WidgetNode::component(#divider) };
    apply_node_attrs(base, &rest, errors)
}

pub(crate) fn expand_component_host(
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut key: Option<TokenStream> = None;
    let mut value_attr: Option<TokenStream> = None;
    let mut rest = Vec::with_capacity(attrs.len());

    for &attr in attrs {
        match normalize_name(&attr.key).as_deref() {
            Some("key") => key = require_attr_value(attr, errors),
            Some("value") => value_attr = require_attr_value(attr, errors),
            _ => rest.push(attr),
        }
    }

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
                "`<Component>` expects either `value={expr}` or a single `{expr}` child",
            );
            None
        }
    };

    let comp_expr = match (value_attr, child_expr) {
        (Some(v), None) | (None, Some(v)) => v,
        (Some(_), Some(_)) => {
            errors.push_spanned(
                el.name(),
                "`<Component>` cannot specify both `value` and a child expression",
            );
            return quote! { ::ironside_widget::WidgetNode::empty() };
        }
        (None, None) => {
            errors.push_spanned(
                el.name(),
                "`<Component>` requires `value={expr}` or a `{expr}` child",
            );
            return quote! { ::ironside_widget::WidgetNode::empty() };
        }
    };

    let base = match key {
        Some(k) => quote! { ::ironside_widget::WidgetNode::keyed_component(#k, #comp_expr) },
        None => quote! { ::ironside_widget::WidgetNode::component(#comp_expr) },
    };
    apply_node_attrs(base, &rest, errors)
}

pub(crate) fn expand_custom_component(
    path: &syn::ExprPath,
    el: &NodeElement<Infallible>,
    attrs: &[&KeyedAttribute],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut key: Option<TokenStream> = None;
    let mut fields: Vec<TokenStream> = Vec::with_capacity(attrs.len() + 1);
    let mut has_children_attr = false;

    for &attr in attrs {
        match &attr.key {
            NodeName::Path(p) if p.qself.is_none() && p.path.segments.len() == 1 => {
                let ident = &p.path.segments[0].ident;
                let name = ident.to_string();
                if name == "key" {
                    key = require_attr_value(attr, errors);
                    continue;
                }
                if name == "children" {
                    has_children_attr = true;
                }
                let val = match &attr.possible_value {
                    KeyedAttributeValue::None => quote! { true },
                    _ => attr_value_tokens(attr, errors).unwrap_or_else(|| quote! { true }),
                };
                fields.push(quote! { #ident: #val });
            }
            other => {
                errors.push_spanned(
                    other,
                    format!(
                        "custom component prop `{other}` must be a valid Rust struct field identifier"
                    ),
                );
            }
        }
    }

    let has_child_nodes = el.children.iter().any(|n| !matches!(n, Node::Comment(_)));
    if has_child_nodes {
        if has_children_attr {
            errors.push_spanned(
                el.name(),
                "custom component cannot specify both a `children` attribute and nested child elements",
            );
        } else {
            let children_vec = expand_children_vec(&el.children, errors);
            fields.push(quote! { children: ::std::convert::Into::into(#children_vec) });
        }
    }

    let instance = quote! { #path { #(#fields),* } };
    match key {
        Some(k) => quote! { ::ironside_widget::WidgetNode::keyed_component(#k, #instance) },
        None => quote! { ::ironside_widget::WidgetNode::component(#instance) },
    }
}

fn resolve_required_label(
    tag_name: &str,
    el: &NodeElement<Infallible>,
    label_attr: Option<TokenStream>,
    errors: &mut RsxErrors,
) -> TokenStream {
    let child_text = expand_text_content(&el.children, errors);
    match (label_attr, child_text) {
        (Some(v), None) | (None, Some(v)) => v,
        (Some(_), Some(_)) => {
            errors.push_spanned(
                el.name(),
                format!("`<{tag_name}>` cannot specify both `label` and text children"),
            );
            quote! { "" }
        }
        (None, None) => {
            errors.push_spanned(
                el.name(),
                format!("`<{tag_name}>` requires a text child or `label={{...}}` attribute"),
            );
            quote! { "" }
        }
    }
}
