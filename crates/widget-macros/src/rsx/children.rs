//! Child list expansion, fragment flattening, and text-content concatenation for `rsx!`.

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use rstml::node::{Infallible, Node, NodeBlock, RawText};
use syn::spanned::Spanned;
use syn::{LitStr, Stmt};

use super::attrs::unwrap_single_expr_block;
use super::{RsxErrors, elements};

/// Extracts inner tokens from a `{...}` node block, unwrapping single-expression blocks to avoid
/// `unused_braces` warnings when passed as function arguments.
pub(crate) fn block_tokens(block: &NodeBlock) -> TokenStream {
    if let NodeBlock::ValidBlock(b) = block
        && b.stmts.len() == 1
        && let Stmt::Expr(inner, None) = &b.stmts[0]
    {
        return unwrap_single_expr_block(inner).to_token_stream();
    }
    block.to_token_stream()
}

/// Expands a slice of `rstml` child nodes into a `Vec<WidgetNode>` expression.
pub(crate) fn expand_children_vec(
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) -> TokenStream {
    let mut stmts = Vec::new();
    push_child_stmts(children, &mut stmts, errors);
    quote! {{
        let mut __ironside_children: ::std::vec::Vec<::ironside_widget::WidgetNode> =
            ::std::vec::Vec::new();
        #(#stmts)*
        __ironside_children
    }}
}

fn push_child_stmts(
    children: &[Node<Infallible>],
    out: &mut Vec<TokenStream>,
    errors: &mut RsxErrors,
) {
    for node in children {
        match node {
            Node::Comment(_) => {}
            Node::Doctype(doc) => {
                errors.push_spanned(doc, "`<!DOCTYPE>` declarations are not supported in `rsx!`");
            }
            Node::Fragment(frag) => {
                // Flatten React-style fragments `<>...</>` directly into the parent container.
                push_child_stmts(&frag.children, out, errors);
            }
            Node::Element(el) => {
                let expr = elements::expand_element(el, errors);
                out.push(quote! { __ironside_children.push(#expr); });
            }
            Node::Text(text) => {
                let lit = &text.value;
                out.push(quote! {
                    __ironside_children.push(::ironside_widget::WidgetNode::text(#lit));
                });
            }
            Node::RawText(raw) => {
                let lit = raw_text_literal(raw);
                out.push(quote! {
                    __ironside_children.push(::ironside_widget::WidgetNode::text(#lit));
                });
            }
            Node::Block(block) => {
                let expr = block_tokens(block);
                out.push(quote! {
                    ::ironside_widget::IntoRsxChildren::append_to(#expr, &mut __ironside_children);
                });
            }
            Node::Custom(_) => unreachable!("Infallible custom node"),
        }
    }
}

/// Expands a single `rstml` node into a `WidgetNode` expression.
pub(crate) fn expand_single_node(node: &Node<Infallible>, errors: &mut RsxErrors) -> TokenStream {
    match node {
        Node::Comment(_) => quote! { ::ironside_widget::WidgetNode::empty() },
        Node::Doctype(doc) => {
            errors.push_spanned(doc, "`<!DOCTYPE>` declarations are not supported in `rsx!`");
            quote! { ::ironside_widget::WidgetNode::empty() }
        }
        Node::Fragment(frag) => super::expand_root_nodes(&frag.children, errors),
        Node::Element(el) => elements::expand_element(el, errors),
        Node::Text(text) => {
            let lit = &text.value;
            quote! { ::ironside_widget::WidgetNode::text(#lit) }
        }
        Node::RawText(raw) => {
            let lit = raw_text_literal(raw);
            quote! { ::ironside_widget::WidgetNode::text(#lit) }
        }
        Node::Block(block) => {
            let expr = block_tokens(block);
            quote! { ::ironside_widget::ergonomics::IntoWidgetNode::into_widget_node(#expr) }
        }
        Node::Custom(_) => unreachable!("Infallible custom node"),
    }
}

/// Extracts text or interpolated expression content from child nodes of text-bearing tags
/// (`<Text>`, `<Button>`, `<PrimaryButton>`, `<Badge>`, `<Placeholder>`).
pub(crate) fn expand_text_content(
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) -> Option<TokenStream> {
    enum Segment {
        Lit(LitStr),
        Expr(TokenStream),
    }

    let mut segments = Vec::new();
    for child in children {
        match child {
            Node::Comment(_) => {}
            Node::Text(t) => segments.push(Segment::Lit(t.value.clone())),
            Node::RawText(r) => segments.push(Segment::Lit(raw_text_literal(r))),
            Node::Block(b) => segments.push(Segment::Expr(block_tokens(b))),
            other => {
                errors.push_spanned(
                    other,
                    "expected a string literal, raw text, or `{expr}` inside text-bearing element",
                );
            }
        }
    }

    match segments.as_slice() {
        [] => None,
        [Segment::Lit(lit)] => Some(lit.to_token_stream()),
        [Segment::Expr(expr)] => Some(expr.clone()),
        _ => {
            let mut fmt_pattern = String::new();
            let mut fmt_args = Vec::new();
            for seg in segments {
                match seg {
                    Segment::Lit(lit) => {
                        for ch in lit.value().chars() {
                            match ch {
                                '{' => fmt_pattern.push_str("{{"),
                                '}' => fmt_pattern.push_str("}}"),
                                c => fmt_pattern.push(c),
                            }
                        }
                    }
                    Segment::Expr(expr) => {
                        fmt_pattern.push_str("{}");
                        fmt_args.push(expr);
                    }
                }
            }
            let pat_lit = LitStr::new(&fmt_pattern, proc_macro2::Span::call_site());
            Some(quote! { ::std::format!(#pat_lit, #(#fmt_args),*) })
        }
    }
}

/// Ensures a leaf tag contains no non-comment child nodes.
pub(crate) fn reject_children(
    tag_name: &str,
    children: &[Node<Infallible>],
    errors: &mut RsxErrors,
) {
    for child in children {
        if !matches!(child, Node::Comment(_)) {
            errors.push_spanned(
                child,
                format!("`<{tag_name} />` does not accept child nodes"),
            );
        }
    }
}

/// Converts unquoted `RawText` into a `LitStr` while preserving readable whitespace.
pub(crate) fn raw_text_literal(raw: &RawText<Infallible>) -> LitStr {
    let text = raw
        .to_source_text(true)
        .unwrap_or_else(|| raw.to_string_best());
    let normalized = collapse_xml_whitespace(&text);
    LitStr::new(&normalized, raw.span())
}

fn collapse_xml_whitespace(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}
