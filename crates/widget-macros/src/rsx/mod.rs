//! XML/JSX-style `rsx!` procedural macro powered by `rstml` (ADR-0026 / ADR-0038).
//!
//! Compiles `<Tag attr={expr}>...</Tag>` trees directly into zero-overhead `::ironside_widget`
//! `WidgetNode`, `StyledNode`, `Interactive`, and `Component` expressions at compile time.

mod attrs;
mod children;
mod controls;
mod elements;
#[cfg(test)]
mod tests;

use std::fmt::Display;

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use rstml::node::{Infallible, Node};
use rstml::{Parser, ParserConfig};

/// Accumulates spanned compile errors while allowing recoverable expansion for IDE completion.
pub(crate) struct RsxErrors {
    items: Vec<TokenStream>,
}

impl RsxErrors {
    pub(crate) fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub(crate) fn push_spanned(&mut self, tokens: impl ToTokens, msg: impl Display) {
        self.items
            .push(syn::Error::new_spanned(tokens, msg).to_compile_error());
    }

    pub(crate) fn push_syn(&mut self, err: syn::Error) {
        self.items.push(err.to_compile_error());
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Expands an `rsx! { ... }` token stream into a `::ironside_widget::WidgetNode` expression.
pub(crate) fn expand(input: TokenStream) -> TokenStream {
    let mut errors = RsxErrors::new();
    let config = ParserConfig::new().recover_block(true);
    let (nodes, diagnostics) = Parser::new(config).parse_recoverable(input).split_vec();

    for diag in diagnostics {
        errors.push_syn(diag.into());
    }

    let body = expand_root_nodes(&nodes, &mut errors);
    if errors.is_empty() {
        body
    } else {
        let errs = errors.items;
        quote! {{
            #(#errs;)*
            #body
        }}
    }
}

pub(crate) fn expand_root_nodes(nodes: &[Node<Infallible>], errors: &mut RsxErrors) -> TokenStream {
    let meaningful: Vec<&Node<Infallible>> = nodes
        .iter()
        .filter(|n| !matches!(n, Node::Comment(_)))
        .collect();

    match meaningful.as_slice() {
        [] => quote! { ::ironside_widget::WidgetNode::empty() },
        [single] => children::expand_single_node(single, errors),
        _ => {
            let children_vec = children::expand_children_vec(nodes, errors);
            quote! { ::ironside_widget::WidgetNode::container(#children_vec) }
        }
    }
}
