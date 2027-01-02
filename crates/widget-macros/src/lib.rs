//! Procedural macros for declarative UI construction in `ironside-widget` (ADR-0015 §6).
//!
//! **Prefer [`rsx!`] as the primary declarative UI syntax** (re-exported via `ironside::prelude::*`
//! and `ironside_widget::rsx!`), compiling XML/JSX-style views at build time with zero runtime
//! overhead directly to native widget trees; [`ui!`] is also provided for block-style authoring.
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

mod codegen;
mod parse;
mod rsx;
mod shorthand;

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

/// Declaratively constructs a `::ironside_widget::WidgetNode` tree using XML/JSX-style syntax
/// powered by `rstml`.
///
/// Compiles at zero runtime cost to standard `::ironside_widget` builders, `StyledNode`
/// modifiers, `Interactive` wrappers, and `Component` nodes.
///
/// Supported forms:
/// - Built-in layout & primitive tags (PascalCase or snake_case): `<Col>`, `<Row>`, `<Stack>`,
///   `<Grid cols={n}>`, `<Container>`, `<Block />`, `<Spacer />`, `<Empty />`, `<Text>`,
///   `<RichText>`, `<Image id={...} />`, `<VectorGraphic>`, `<Overlay spec={...}>`,
///   `<Placeholder>`, `<PrimaryButton>`, `<Button>`, `<Badge>`, `<Divider />`, `<Component>`
/// - React-style fragments `<>...</>` (flattened directly into parent containers) and XML comments
/// - All `StyledNode` modifiers as flag (`surface`, `items_center` / `items-center`, `bold`) or
///   value (`p={20}`, `gap={12.0}`, `bg={color}`, `style={...}`, `semantics={...}`, `on_click={...}`)
///   attributes
/// - Dynamic Rust child blocks `{expr}` via `IntoRsxChildren` (`WidgetNode`, `Option<T>`, `Vec<T>`)
/// - Custom `Component` structs as PascalCase or path tags (`<MyCard key="k" title="Hi" />`)
#[proc_macro]
pub fn rsx(input: TokenStream) -> TokenStream {
    rsx::expand(input.into()).into()
}
