//! Procedural macros for declarative UI construction in `ironside-widget` (ADR-0015 §6).

mod codegen;
mod parse;

use proc_macro::TokenStream;
use syn::parse_macro_input;

/// Declaratively constructs a `::ironside_widget::WidgetNode` tree using pure Rust syntax.
///
/// Expands exclusively to `::ironside_widget` paths and standard chained builder calls.
///
/// Supported forms:
/// - `empty`
/// - `text(expr)` or `text(expr) { style: ..., semantics: ... }`
/// - `placeholder(expr)` or `placeholder(expr) { ... }`
/// - `component(expr)` or `component(expr) { ... }`
/// - `keyed_component(key_expr, expr)` or `keyed_component(key_expr, expr) { ... }`
/// - `container { style: ..., semantics: ..., <children...> }`
/// - `if cond { <children...> } [else { <children...> }]` inside `container`
/// - `for pat in iter { <children...> }` inside `container`
/// - `on_event(ctx): |ev| ...` and `focusable(ctx): true` inside element blocks
#[proc_macro]
pub fn ui(input: TokenStream) -> TokenStream {
    let node = parse_macro_input!(input as parse::UiNode);
    codegen::expand_root(&node).into()
}
