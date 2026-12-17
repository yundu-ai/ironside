# Headless UI Testing Seam (`UiTestHarness`)

Ironside provides a windowless, GPU-free UI testing seam (`ironside_widget::UiTestHarness`) as the
official replacement for DOM/SSR snapshot testing (such as `dioxus-ssr`).

## Why `UiTestHarness`

- **Deterministic & Fast**: Runs on native targets and `wasm32-wasip2` without a display server or GPU.
- **Behavior-First Assertions**: Mount any `Component`, inject pointer, keyboard, or IME events, and
  assert against projected `SemanticTree` roles/states or `RenderScene` draw calls.

## Example: Mount, Interact, Assert

```rust
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{TextInput, TextInputMode, UiTestHarness};

let editor = Signal::new(TextEditor::new());
let mut harness = UiTestHarness::mount(
    TextInput::new(editor.clone())
        .mode(TextInputMode::SingleLine)
        .semantic_key(SemanticKey::new("form/url").unwrap()),
    Size::new(320.0, 80.0),
);
harness.runtime_mut().focus_next();
harness.commit_ime("https://example.invalid/file.bin").unwrap();
assert_eq!(editor.get().text, "https://example.invalid/file.bin");
```

See runnable end-to-end examples covering text input, multi-select `DataTable`, and modal dialog
open/dismiss in `crates/widget/tests/ui_test_seam_examples.rs`.
