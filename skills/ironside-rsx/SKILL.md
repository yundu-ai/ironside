---
name: ironside-rsx
description: Use whenever writing, editing, or refactoring declarative UI views, components, layouts, forms, cards, buttons, lists, or dialogs in Ironside. Always prefer the `rsx!` proc-macro from `ironside-widget-macros` (re-exported via `ironside::prelude::*` and `ironside_widget::rsx!`) over manual `WidgetNode` builder boilerplate. Covers built-in tags (`Col`, `Row`, `Stack`, `Grid`, `Text`, `PrimaryButton`, `Button`, `Badge`, `Divider`, `Spacer`, `Image`, `RichText`, `VectorGraphic`), `StyledNode` shorthand attributes (`surface`, `p`, `gap`, `items-center`, `muted`, `title_md`), `Copy` `Signal<T>` bindings, event handlers (`on_click`, `on_event`), custom `Component` structs, and opt-in `.native()` platform controls.
license: Apache-2.0
compatibility: Requires `ironside` (or `ironside-widget` + `ironside-widget-macros`) 0.7.0+ with Rust 1.85+ (Edition 2024). Zero Web DOM/HTML runtime; compiles at build time directly into native widget trees.
metadata:
  author: yundu-ai
  version: "0.8.1"
  spec: "https://agentskills.io/specification"
---

**English** | [简体中文](SKILL.zh-CN.md)

# Ironside `rsx!` Declarative UI Guide

**Always prefer `rsx!`** (provided by `ironside-widget-macros` and re-exported in `ironside::prelude::*` and `ironside_widget::rsx!`) when authoring declarative Ironside views. `rsx!` parses XML/JSX-style trees at compile time via `rstml` and expands with zero runtime overhead directly to native `WidgetNode`, `StyledNode`, `Interactive`, and `Component` expressions—with zero HTML, CSS, DOM, or WebView runtime.

## 1. Canonical Starter Component

```rust
use ironside::prelude::*;

struct Counter(Signal<usize>);

impl Component for Counter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0; // Signal<T> is Copy — no .clone() needed
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>
                        "Increment"
                    </PrimaryButton>
                </Row>
                <Text muted>"Pure-native Ironside UI compiled via rsx!."</Text>
            </Col>
        }
    }
}
```

## 2. Authoring Rules & Best Practices

1. **Prefer `rsx!` by default**: Reach for `rsx! { ... }` first for all layouts, text, buttons, cards, and component composition. Only drop down to raw `WidgetNode` / `StyledNode` builders when dynamically constructing nodes outside a macro context.
2. **Use hyphenated or snake_case `StyledNode` attributes**: `items-center` and `items_center` are equivalent (`rsx!` normalizes `-` to `_`). Integer literals such as `p={20}` or `gap={12}` automatically coerce to `f32`.
3. **Leverage `Copy` `Signal<T>` handles**: `Signal<T>` is a thread-local generational `Copy` handle. Pass `count.updater(|n| *n += 1)`, `flag.toggler()`, or `value.setter(...)` directly into `on_click={...}` without `.clone()`.
4. **Keep dynamic nodes clean**: Embed any expression returning `WidgetNode` (or `Option<WidgetNode>` / `Vec<WidgetNode>` / iterators via `IntoRsxChildren`) directly as `{expr}` inside container children. Do not use dynamic `{...}` tag names.
5. **Compose custom `Component` structs as PascalCase tags**: Any `struct MyCard` implementing `Component` can be rendered as `<MyCard ... />` or hosted via `<Component value={my_card} />`.
6. **Use `.native()` only when OS native controls are explicitly desired**: Standard controls (`TextInput`, `NumberInput`, `TextArea`, `DatePicker`, `Select`, `Switch`) render on GPU by default and mount OS-native controls via **Native View Island** when `.native()` is called.

## 3. Progressive Disclosure Reference

- [Complete `rsx!` Built-in Tags, Attributes & Patterns](references/rsx-syntax.md): Exhaustive tag list, attribute categories, event handling, custom components, and common compiler diagnostics.
- For five-layer workspace architecture & CI gates (`cargo gate:crates`): see `ironside`.
- For CLI scaffolding (`is new`) and live preview (`is dev --devtools` / `--qr`): see `ironside-cli`.
