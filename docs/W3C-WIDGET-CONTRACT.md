# Ironside Platform & Widget Specification (WHATWG & W3C Alignment)

> **Status:** Draft Living Standard (v0.7.x)  
> **Normative References:**
> - **WHATWG Living Standards** (`https://spec.whatwg.org/` / `https://github.com/whatwg`):
>   - [DOM Standard](https://dom.spec.whatwg.org/) — Event dispatch (capture / target / bubble), `stopPropagation` / `preventDefault`, tree invariants, `AbortSignal`
>   - [HTML Standard](https://html.spec.whatwg.org/) — Event loop & rendering opportunities (§8.1.7), focus management (§6.6), form controls (§4.10 & §15.5), drag-and-drop (§6.11)
>   - [Infra Standard](https://infra.spec.whatwg.org/) — Exact definitions for scalar values, code points, UTF-8/UTF-16 indices, ordered sets/maps
>   - [Encoding Standard](https://encoding.spec.whatwg.org/) — UTF-8 ↔ UTF-16 offset conversion for OS IME bridges (macOS / Windows / iOS / Android / HarmonyOS)
>   - [URL Standard](https://url.spec.whatwg.org/) — Deep-link URI & `text/uri-list` parsing and normalization
>   - [Notifications API Standard](https://notifications.spec.whatwg.org/) — OS notification lifecycle & action callbacks
>   - [Streams Standard](https://streams.spec.whatwg.org/) — Backpressure-aware streaming content (e.g. streaming Markdown, remote media/bitmaps)
> - **W3C Specifications**:
>   - [UI Events](https://w3c.github.io/uievents/) & [Pointer Events Level 3](https://w3c.github.io/pointerevents/) — Unified Mouse/Touch/Pen model, pointer capture, IME composition events
>   - [CSS Basic User Interface Module Level 4 (CSS UI 4)](https://drafts.csswg.org/css-ui-4/) — Insertion caret, `outline`, `cursor`, `user-select`
>   - [CSS Box Sizing / Flexbox / Grid Layout](https://drafts.csswg.org/css-grid-2/) — Intrinsic sizing, `min-width: 0`, `repeat(auto-fit, minmax(..., 1fr))`
>   - [WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria-1.2/) — Roles, states, live regions, keyboard interaction patterns

The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHOULD**, and **MAY** in this document are to be interpreted as described in RFC 2119 (matching WHATWG / W3C specification conventions).

---

## 1. Architecture Mapping: WHATWG / W3C Standards → Ironside Crates

| Standard | Core Mechanism | Ironside Layer / Crate |
| --- | --- | --- |
| **WHATWG Infra & Encoding** | Scalar values, grapheme boundaries, UTF-8 ↔ UTF-16 IME offsets | `ironside-core::text`, `ironside-engine::runtime::ime` |
| **WHATWG DOM** | Tree invariants, 3-phase event dispatch, cancellation | `ironside-core::widget`, `ironside-engine::runtime` |
| **WHATWG HTML (Event Loop)** | Task queue → reactive flush → layout → paint opportunity (vsync) | `ironside-reactivity`, `ironside-engine`, `ironside` / desktop host |
| **WHATWG HTML (Forms & Focus)** | Focus ring, roving tabindex, modal focus trapping, form controls | `ironside-engine::runtime`, `ironside-widget` |
| **WHATWG HTML (Drag & Drop)** | External file/URI drop hover/drop/cancel lifecycle | `ironside-platform`, `ironside-engine::runtime` |
| **WHATWG URL & Notifications** | Deep-link parsing, `file://` URI decoding, desktop notifications | `ironside-platform::desktop_services` |
| **W3C Pointer & UI Events** | Unified Mouse/Touch/Pen, pointer capture, IME composition | `ironside-core::component`, `ironside-engine::runtime` |
| **W3C CSS UI 4 / Grid / Flex** | Out-of-flow caret & outline, CSS Grid tracks, zero layout shift | `ironside-core::style`, `ironside-engine::layout`, `ironside-widget` |
| **W3C WAI-ARIA 1.2** | Semantic Tree, AccessKit projection, screen-reader actions | `ironside-core::semantic`, `ironside-platform::a11y` |

---

## 2. Event Loop, DOM Dispatch & Pointer Capture (WHATWG DOM & HTML §8.1.7, W3C Pointer Events)

1. **Deterministic Rendering Opportunity**: External async events (network, IPC, timers, tray callbacks) **MUST** enqueue onto the UI thread event loop, batch reactive signal updates, run a single `flush()` (rebuild + incremental layout), and paint once per vsync frame.
2. **Event Propagation Order**: Pointer and keyboard events **MUST** follow deterministic target resolution and bubble propagation (`EventPropagation::Continue` vs `Stop`). Modal overlays **MUST** intercept outside pointer-down events and trap Tab focus within the modal subtree.
3. **Pointer Capture**: Controls supporting drag interactions (text selection drag, slider thumb, split-pane handle, table column resize) **MUST** retain pointer move/up delivery even when the cursor leaves the control's bounding box until pointer-up or cancel.
4. **IME Composition Contract (UI Events + Encoding)**:
   - Preedit (`compositionupdate`) **MUST NOT** trigger final `on_submit` or corrupt undo history until `compositionend` (`ImeEventKind::Commit`).
   - All byte indices **MUST** clamp to valid UTF-8 scalar value and extended grapheme cluster boundaries (WHATWG Infra); bridges speaking UTF-16 (Cocoa/UIKit/Win32/Android) **MUST** convert offsets via `utf16_offset_to_byte_offset`.

---

## 3. Core Layout & Zero-Layout-Shift Invariants (W3C CSS Box / UI 4)

1. **Zero Layout Shift on Transient UI State**: Focus, hover, active, caret blink, caret movement, selection drag, and validation highlight **MUST NOT** alter the layout box (`x`, `y`, `width`, `height`) of the target widget or any sibling widget.
2. **Single Source of Truth for Text Metrics**: Rendering, layout measurement, caret geometry, and pointer hit-testing **MUST** share the exact same `TextLayoutEngine` instance. Graphical desktop hosts **MUST** install `CosmicTextLayoutEngine` via `ironside_core::text::set_active_text_layout_engine` before mounting any window.

---

## 4. Text Editing Controls (`TextInput`, `CodeEditor` ↔ WHATWG `<input>` / `<textarea>`)

### 4.1 Caret Rendering (W3C CSS UI 4 §5)
- **Out-of-Flow Overlay**: The insertion caret **MUST** be rendered as an out-of-flow paint overlay (`Position::Absolute`, anchored to the line box with `top: 0; bottom: 0; left: caret_x`).
- **No Text Run Splitting**: A focused control **MUST NOT** split a line of text into separate sibling text nodes around the caret (e.g. `[before] [1px bar] [after]`) and **MUST NOT** rely on negative-margin flow hacks (`margin-right: -1px`). Splitting breaks kerning, ligatures, BiDi reordering, and subpixel glyph rounding, causing visible horizontal jitter on every click or arrow press.
- **Exact Caret Placement**: `caret_x` **MUST** be queried from `ShapedParagraph::caret_rect(local_cursor, TextLayoutAffinity::Downstream)` on the exact unsplit line text being rendered.

### 4.2 Selection, Placeholder & Horizontal Scrolling
- When empty and focused, the placeholder **MUST** share the same line box as the caret at `x = 0` without shifting line height.
- Single-line horizontal scrolling (`scroll_x`) **MUST** compute visible byte windows from `ShapedParagraph` glyph advances rather than fixed character counts.
- Selection highlights and IME preedit underlines **SHOULD** render over the continuous text run without inserting layout-affecting boxes.

---

## 5. Numeric Controls (`NumberInput` ↔ WHATWG `<input type="number">`)

- **No Wrapping of Numeric Value**: The formatted numeric value inside `NumberInput` **MUST NOT** wrap across lines (e.g., `"32"` wrapping into `"3\n2"`). The value slot **MUST** declare `flex_shrink: Some(0.0)` and a non-zero `min_width` sufficient for multi-digit values.
- **Tabular Alignment**: Numeric readouts **SHOULD** use tabular figures (`tabular-nums`) or fixed minimum width so stepping with `-` / `+` or arrow keys does not jitter stepper buttons.
- **Keyboard Parity**: `ArrowUp` / `ArrowDown` step by `step`, `Home` / `End` jump to `min` / `max`, and invalid partial drafts revert cleanly on `Escape` or blur.

---

## 6. Buttons (`Button` ↔ WHATWG `<button>`)

- **Neutral Default Appearance (HTML §15.5.4)**: A bare `Button::new(label)` **SHOULD** default to a neutral control surface (`surface_control` + `border_normal` + `text_primary`), matching browser `<button>` and modern design systems (shadcn/ui, Tailwind UI). Accent fill (`accent_primary` + `text_on_accent`) **MUST** be reserved for explicit `Primary` buttons (`primary_button` / `ButtonVariant::Primary`), and danger fill for `Destructive` actions.
- **Non-Crushing Labels**: Buttons inside horizontal toolbars **MUST** default to `flex_shrink: Some(0.0)` so labels are never crushed into vertical single-character stacks when siblings compete for width.
- **Style Override Precedence**: User-supplied `.style(...)` on `Button` **MUST** override default background, border, color, and state styles cleanly without requiring wrapper-node hacks.

---

## 7. Focus Indicators, Accessibility & Responsive Grid Forms

- **Focus Ring (CSS UI 4 `outline`)**: Focus indicators **MUST NOT** change `border.width` or `padding` on focus; focus rings must either keep constant border width (changing only `border.color`) or paint as an out-of-flow outline ring.
- **Window Initialization Order (AccessKit / WAI-ARIA)**: Native desktop hosts **MUST** construct OS windows with `visible = false`, attach `WinitAccessKitAdapter`, and only then call `set_visible(true)`.
- **Responsive Grid Forms (CSS Grid)**: Multi-column forms **SHOULD** use `LayoutMode::Grid` (`GridTrack::Fr(1.0)` or `GridTrack::AutoFit { min_px }`) with `min_width: Some(0.0)` on grid items, preventing flex-row squeezing and eliminating fragile hard-coded per-viewport pixel widths.

---

## 8. WPT-Style Conformance & Regression Checklist

Following the Web Platform Tests (WPT) discipline, every normative rule above requires a deterministic headless `UiTestHarness` regression test verifying geometry and state transitions (not only rendered text presence):
1. `caret_movement_never_splits_or_shifts_text_layout` — `0.0 lp` text `Rect` shift across all caret positions.
2. `text_input_click_hit_and_drag_selection_proportional_cjk_emoji_within_one_px` — `<= 1.0 lp` hit-test accuracy on proportional ASCII, CJK, and emoji.
3. Focus / hover / active state transitions preserve sibling layout `Rect` identically (`0.0 lp` shift).
4. Narrow-container stress tests confirm `NumberInput` and `Button` never crush multi-digit values or short labels into vertical character stacks.
