# `rsx!` Syntax & Built-in Elements Reference

Source of truth: `crates/widget-macros/src/rsx/{mod,elements,controls,attrs,children}.rs`.

## 1. Built-in Layout & Content Elements

Both PascalCase and snake_case forms are supported (`<Col>` / `<col>`, `<RichText>` / `<rich_text>`):

| Element | Purpose | Children / Required Attrs |
| :--- | :--- | :--- |
| `<Col>` / `<Row>` / `<Stack>` / `<Container>` | Flex column, flex row, overlay stack, generic container | Accepts any child nodes & `{expr}` |
| `<Grid columns={n}>` | CSS-Grid-like Taffy grid container | Accepts children & grid attributes |
| `<Block />` | Leaf styled box | No children |
| `<Spacer />` / `<Spacer size={12} />` | Flexible or fixed spacer | No children |
| `<Empty />` | Zero-size empty node | No children, no attributes |
| `<Text>` | Text node with literal & `{expr}` interpolation | `"Count: " {count.get()}` |
| `<RichText value={...} />` | Multi-span inline styled rich text (`DrawCall::RichText`) | `value={expr}` |
| `<Image ... />` | Bitmap image leaf | Image source attrs, no children |
| `<VectorGraphic value={...} />` | GPU MSAA 4x vector graphic leaf | `value={expr}` |
| `<Overlay>` | Overlay-stack positioned layer | Accepts children |
| `<Placeholder ... />` | Semantic placeholder leaf | Value attr |

## 2. Built-in Control Tags & Custom Components

| Tag | Expansion | Common Attributes |
| :--- | :--- | :--- |
| `<PrimaryButton on_click={...}>"Save"</PrimaryButton>` | `ironside_widget::primary_button(label, handler)` | `label={...}` or child text, `on_click={...}`, any `StyledNode` modifier |
| `<Button on_click={...} disabled={false}>"Cancel"</Button>` | `WidgetNode::component(Button::new(label)...)` | `label`, `on_click`, `disabled`, `semantic_key`, `style` |
| `<Badge tone={...}>"v0.7.0"</Badge>` | `WidgetNode::component(Badge::new(label)...)` | `label`, `tone` |
| `<Divider />` / `<Divider vertical />` | Horizontal or vertical divider | `vertical` flag, no children |
| `<Component value={my_comp} />` | Generic `WidgetNode::component(my_comp)` host | `value={expr}` |
| `<MyStruct field={val} />` | Custom PascalCase `Component` struct instantiation | Struct fields / children |

## 3. Standard Node, Style & Event Attributes

- **Style modifiers (`StyledNode`)**:
  - Bare boolean flags (or `flag={bool_expr}`): `surface`, `muted`, `title_md`, `items-center` / `items_center`, `justify-between`, `cursor-pointer`, etc.
  - Numeric (`f32`, unsuffixed ints auto-coerced): `p={20}`, `px={16}`, `py={8}`, `gap={12}`, `w={240}`, `h={40}`, `radius={8}`, etc.
  - Tuple shorthands: `size={(w, h)}`, `border={(width, color)}`, `transition={(ms, easing)}`.
  - Explicit style struct merge: `style={Style::default()...}`.
- **Semantics & Accessibility**: `semantics={...}`, `semantic_key={...}`, `a11y_label={...}`, `id={...}`.
- **Events & Focus**: `on_click={move || ...}`, `on_event={move |ev| ...}`, `focusable` / `focusable={bool}`.

## 4. Common Compile-Time Rules

- Single-expression blocks (`attr={expr}`) unwrap cleanly without triggering `unused_braces`.
- Bare `{...}` attribute blocks and dynamic `{...}` tag names are rejected with spanned compile errors; pass named attributes (`style={expr}`) and embed dynamic subtrees as `{expr}` children instead.
