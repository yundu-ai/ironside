use proc_macro2::TokenStream;
use quote::quote;

use crate::parse::{UiAttr, UiChild, UiNode};

pub(crate) fn expand_root(node: &UiNode) -> TokenStream {
    expand_node(node)
}

fn expand_node(node: &UiNode) -> TokenStream {
    match node {
        UiNode::Empty => quote! { ::ironside_widget::WidgetNode::empty() },
        UiNode::NodeExpr(expr) => quote! { (#expr) },
        UiNode::Text { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::text(#expr) };
            apply_attrs(base, attrs)
        }
        UiNode::Placeholder { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::placeholder(#expr) };
            apply_attrs(base, attrs)
        }
        UiNode::Component { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::component(#expr) };
            apply_attrs(base, attrs)
        }
        UiNode::KeyedComponent { key, expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::keyed_component(#key, #expr) };
            apply_attrs(base, attrs)
        }
        UiNode::Container { attrs, children } => {
            let child_stmts: Vec<TokenStream> = children.iter().map(expand_child_push).collect();
            let base = quote! {
                ::ironside_widget::WidgetNode::container({
                    let mut __ironside_children: ::std::vec::Vec<::ironside_widget::WidgetNode> =
                        ::std::vec::Vec::new();
                    #(#child_stmts)*
                    __ironside_children
                })
            };
            apply_attrs(base, attrs)
        }
    }
}

fn expand_child_push(child: &UiChild) -> TokenStream {
    match child {
        UiChild::Node(node) => {
            let expr = expand_node(node);
            quote! { __ironside_children.push(#expr); }
        }
        UiChild::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let then_stmts: Vec<TokenStream> = then_branch.iter().map(expand_child_push).collect();
            if else_branch.is_empty() {
                quote! {
                    if #cond {
                        #(#then_stmts)*
                    }
                }
            } else {
                let else_stmts: Vec<TokenStream> =
                    else_branch.iter().map(expand_child_push).collect();
                quote! {
                    if #cond {
                        #(#then_stmts)*
                    } else {
                        #(#else_stmts)*
                    }
                }
            }
        }
        UiChild::For { pat, iter, body } => {
            let body_stmts: Vec<TokenStream> = body.iter().map(expand_child_push).collect();
            quote! {
                for #pat in #iter {
                    #(#body_stmts)*
                }
            }
        }
    }
}

fn apply_attrs(mut expr: TokenStream, attrs: &[UiAttr]) -> TokenStream {
    let mut side_effects = Vec::new();
    for attr in attrs {
        match attr {
            UiAttr::Style(style) => {
                expr = quote! { (#expr).with_style(#style) };
            }
            UiAttr::Semantics(sem) => {
                expr = quote! { (#expr).semantics(#sem) };
            }
            UiAttr::OnEvent { ctx, handler } => {
                side_effects.push(quote! { (#ctx).on_event(#handler); });
            }
            UiAttr::Focusable { ctx, value } => {
                side_effects.push(quote! { (#ctx).set_focusable(#value); });
            }
        }
    }
    if side_effects.is_empty() {
        expr
    } else {
        quote! {{
            #(#side_effects)*
            #expr
        }}
    }
}
