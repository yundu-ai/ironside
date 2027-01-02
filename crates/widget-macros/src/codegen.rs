use proc_macro2::TokenStream;
use quote::quote;

use crate::parse::{StyleShorthand, UiAttr, UiChild, UiNode};

pub(crate) fn expand_root(node: &UiNode) -> TokenStream {
    expand_node(node, true)
}

fn expand_node(node: &UiNode, is_root: bool) -> TokenStream {
    match node {
        UiNode::Empty => quote! { ::ironside_widget::WidgetNode::empty() },
        UiNode::NodeExpr(expr) => quote! { (#expr) },
        UiNode::Text { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::text(#expr) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::RichText { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::rich_text(#expr) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::Image { id, alt, attrs } => {
            let base = match alt {
                Some(alt_expr) => {
                    quote! { ::ironside_widget::WidgetNode::image_with_alt(#id, #alt_expr) }
                }
                None => quote! { ::ironside_widget::WidgetNode::image(#id) },
            };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::VectorGraphic { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::vector_graphic(#expr) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::Overlay { spec, child, attrs } => {
            let child_ts = expand_node(child, false);
            let base = quote! { ::ironside_widget::WidgetNode::overlay(#spec, #child_ts) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::Placeholder { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::placeholder(#expr) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::Component { expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::component(#expr) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::KeyedComponent { key, expr, attrs } => {
            let base = quote! { ::ironside_widget::WidgetNode::keyed_component(#key, #expr) };
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::Container { attrs, children } => {
            let base = expand_container_vec(children);
            apply_attrs(base, None, attrs, is_root)
        }
        UiNode::Row { attrs, children } => {
            let base = expand_container_vec(children);
            let default_style = quote! { ::ironside_widget::Style::empty().flex_row() };
            apply_attrs_with_layout(
                base,
                Some(default_style),
                Some(quote! { .flex_row() }),
                attrs,
                is_root,
            )
        }
        UiNode::Col { attrs, children } => {
            let base = expand_container_vec(children);
            let default_style = quote! { ::ironside_widget::Style::empty().flex_col() };
            apply_attrs_with_layout(
                base,
                Some(default_style),
                Some(quote! { .flex_col() }),
                attrs,
                is_root,
            )
        }
        UiNode::Stack { attrs, children } => {
            let base = expand_container_vec(children);
            let default_style = quote! { ::ironside_widget::Style::empty().stack() };
            apply_attrs_with_layout(
                base,
                Some(default_style),
                Some(quote! { .stack() }),
                attrs,
                is_root,
            )
        }
        UiNode::Spacer { size, attrs } => {
            let base = match size {
                Some(sz) => quote! { ::ironside_widget::spacer_px(#sz) },
                None => quote! { ::ironside_widget::spacer() },
            };
            apply_attrs(base, None, attrs, is_root)
        }
    }
}

fn expand_container_vec(children: &[UiChild]) -> TokenStream {
    let child_stmts: Vec<TokenStream> = children.iter().map(expand_child_push).collect();
    quote! {
        ::ironside_widget::WidgetNode::container({
            let mut __ironside_children: ::std::vec::Vec<::ironside_widget::WidgetNode> =
                ::std::vec::Vec::new();
            #(#child_stmts)*
            __ironside_children
        })
    }
}

fn expand_child_push(child: &UiChild) -> TokenStream {
    match child {
        UiChild::Node(node) => {
            let expr = expand_node(node, false);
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
        UiChild::IfLet {
            pat,
            expr,
            then_branch,
            else_branch,
        } => {
            let then_stmts: Vec<TokenStream> = then_branch.iter().map(expand_child_push).collect();
            if else_branch.is_empty() {
                quote! {
                    if let #pat = #expr {
                        #(#then_stmts)*
                    }
                }
            } else {
                let else_stmts: Vec<TokenStream> =
                    else_branch.iter().map(expand_child_push).collect();
                quote! {
                    if let #pat = #expr {
                        #(#then_stmts)*
                    } else {
                        #(#else_stmts)*
                    }
                }
            }
        }
        UiChild::Match { expr, arms } => {
            let arm_ts: Vec<TokenStream> = arms
                .iter()
                .map(|arm| {
                    let pat = &arm.pat;
                    let body_stmts: Vec<TokenStream> =
                        arm.body.iter().map(expand_child_push).collect();
                    if let Some(guard) = &arm.guard {
                        quote! {
                            #pat if #guard => {
                                #(#body_stmts)*
                            }
                        }
                    } else {
                        quote! {
                            #pat => {
                                #(#body_stmts)*
                            }
                        }
                    }
                })
                .collect();
            quote! {
                match #expr {
                    #(#arm_ts)*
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

fn apply_attrs(
    expr: TokenStream,
    default_style: Option<TokenStream>,
    attrs: &[UiAttr],
    is_root: bool,
) -> TokenStream {
    apply_attrs_with_layout(expr, default_style, None, attrs, is_root)
}

fn apply_attrs_with_layout(
    mut expr: TokenStream,
    default_style: Option<TokenStream>,
    enforce_layout: Option<TokenStream>,
    attrs: &[UiAttr],
    is_root: bool,
) -> TokenStream {
    let mut root_side_effects = Vec::new();
    let mut interactive_calls = Vec::new();
    let mut merged_style = default_style;

    for attr in attrs {
        match attr {
            UiAttr::Style(style) => {
                merged_style = Some(match merged_style {
                    Some(prev) => quote! { (#prev).merge(&(#style)) },
                    None => quote! { (#style) },
                });
            }
            UiAttr::StyleShorthand(shorthand) => {
                let patch = expand_style_shorthand(shorthand);
                merged_style = Some(match merged_style {
                    Some(prev) => quote! { (#prev).merge(&(#patch)) },
                    None => patch,
                });
            }
            UiAttr::Semantics(sem) => {
                expr = quote! { (#expr).semantics(#sem) };
            }
            UiAttr::OnEvent { ctx, handler } => {
                if is_root && let Some(ctx_ident) = ctx {
                    root_side_effects.push(quote! { (#ctx_ident).on_event(#handler); });
                } else {
                    interactive_calls.push(quote! { .on_event(#handler) });
                }
            }
            UiAttr::OnClick { handler } => {
                interactive_calls.push(quote! { .on_click(#handler) });
            }
            UiAttr::Focusable { ctx, value } => {
                if is_root && let Some(ctx_ident) = ctx {
                    root_side_effects.push(quote! { (#ctx_ident).set_focusable(#value); });
                } else {
                    interactive_calls.push(quote! { .focusable(#value) });
                }
            }
        }
    }

    if let Some(style_ts) = merged_style {
        let final_style = match enforce_layout {
            Some(enforce) => quote! { (#style_ts)#enforce },
            None => style_ts,
        };
        expr = quote! { (#expr).with_style(#final_style) };
    }

    if !interactive_calls.is_empty() {
        expr = quote! {
            ::ironside_widget::Interactive::new(#expr)
                #(#interactive_calls)*
                .into_node()
        };
    }

    if root_side_effects.is_empty() {
        expr
    } else {
        quote! {{
            #(#root_side_effects)*
            #expr
        }}
    }
}

fn expand_style_shorthand(shorthand: &StyleShorthand) -> TokenStream {
    match shorthand {
        StyleShorthand::Pad(v) => quote! { ::ironside_widget::Style::empty().padding_all(#v) },
        StyleShorthand::PadX(v) => {
            quote! { ::ironside_widget::Style::empty().padding_start(#v).padding_end(#v) }
        }
        StyleShorthand::PadY(v) => quote! { ::ironside_widget::Style::empty().padding_xy(0.0, #v) },
        StyleShorthand::PadStart(v) => {
            quote! { ::ironside_widget::Style::empty().padding_start(#v) }
        }
        StyleShorthand::PadEnd(v) => quote! { ::ironside_widget::Style::empty().padding_end(#v) },
        StyleShorthand::Gap(v) => quote! { ::ironside_widget::Style::empty().gap(#v) },
        StyleShorthand::Bg(v) => quote! { ::ironside_widget::Style::empty().bg(#v) },
        StyleShorthand::Color(v) => quote! { ::ironside_widget::Style::empty().color(#v) },
        StyleShorthand::FontSize(v) => quote! { ::ironside_widget::Style::empty().font_size(#v) },
        StyleShorthand::Bold(v) => quote! {
            if #v { ::ironside_widget::Style::empty().bold() } else { ::ironside_widget::Style::empty() }
        },
        StyleShorthand::Rounded(v) => quote! { ::ironside_widget::Style::empty().radius(#v) },
        StyleShorthand::Width(v) => quote! { ::ironside_widget::Style::empty().width(#v) },
        StyleShorthand::Height(v) => quote! { ::ironside_widget::Style::empty().height(#v) },
        StyleShorthand::ItemsCenter(v) => quote! {
            if #v {
                ::ironside_widget::Style::empty().cross_align(::ironside_widget::ironside_core_flex_center())
            } else {
                ::ironside_widget::Style::empty()
            }
        },
        StyleShorthand::CursorPointer(v) => quote! {
            if #v {
                ::ironside_widget::Style::empty().cursor(::ironside_widget::ironside_core_cursor_pointer())
            } else {
                ::ironside_widget::Style::empty()
            }
        },
    }
}
