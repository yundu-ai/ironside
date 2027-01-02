# ironside-core

**English** | [简体中文](README.zh-CN.md)

Shared pure-data models and core protocols for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-core` sits at **Layer 2** of the Ironside workspace architecture. It defines the foundational geometry, typed styling, unified `Semantic Tree`, Agent governance contracts, component/widget models, renderer-agnostic `RenderScene`, `Renderer` trait, text/i18n/theme/viewport/system-UI models, native control & OS capability protocols, and accessibility projection—carrying only `serde`, `serde_json`, `unicode-bidi`, and `unicode-segmentation` by default (with optional `schemars` behind `schema` and `fixed_decimal` / `icu_decimal` / `icu_locale_core` behind `icu4x`) and zero layout, GPU, windowing, terminal, or async runtime dependencies.

## Modules

| Module            | Responsibilities                                                                                                                                                                                                        |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `types`           | Core identifiers (`WidgetId`, `ComponentId`, `IdGenerator`) and unified `Error` enum                                                                                                                                    |
| `geometry`        | 2D geometry primitives (`Point`, `Size`, `Rect`, `Insets`, `Transform`)                                                                                                                                                 |
| `style`           | Typed Rust style definitions (`Style`, `StateStyle`, `Color`, `Border`, `LayoutMode`, `FlexLayout`, `StackLayout`, `Overflow`) without CSS                                                                              |
| `theme`           | Pure-data design tokens and runtime `ThemeMode` (`Light` / `Dark` / `System`) definitions                                                                                                                               |
| `viewport`        | Six-platform adaptive viewport breakpoints (`ViewportClass`), `TargetPlatform`, and primary input modality (`InputModality`) environment signals                                                                        |
| `system_ui`       | Cross-platform `WindowInsets`, `SafeArea`, `SystemBarsConfig`, `EdgeToEdgeMode`, `DisplayInfo`, `WindowDecorations`, `SystemAppearance`, and Haptics contracts (zero OS SDK dependencies)                               |
| `component`       | Composable `Component` / `VoidComponent` traits, `BuildContext`, `WidgetNode`, and UI `Event` types                                                                                                                     |
| `widget`          | Runtime `Widget`, `WidgetKind`, `WidgetTree`, and `WidgetChanges` models                                                                                                                                                |
| `scene`           | Renderer-agnostic `RenderScene`, `DrawCall`, `Clip`, `PathOp`, `TransformOp`, and `ImageId`                                                                                                                             |
| `render`          | Backend-independent `Renderer` trait (`render`, `name`, `supports`)                                                                                                                                                     |
| `text`            | `TextStyle`, `TextAlign`, `TextMetrics`, BiDi/grapheme utilities, and `TextEditor` models                                                                                                                               |
| `rich_text`       | Inline mixed-styling rich text span models (`TextSpan`, `TextSpanStyle`)                                                                                                                                                |
| `i18n`            | BCP-47 `LocaleId`, Unicode CLDR 6-category pluralization, message catalogs, and multi-locale `I18nBundle` lookup with `{name}` interpolation                                                                            |
| `semantic`        | Unified `SemanticTree`, `SemanticTreeBuilder`, stable `SemanticKey` paths, 8 standard semantic families (`SemanticFamily` / `SemanticRole`), `ActionBinding`, media tracks, and vector graphic payloads                 |
| `agent`           | Agent Kernel contracts: `Actor`, `ActorKind`, `ActionDescriptor`, `ActionRequest`, `ActionOutcome`, `ActionRisk`, `Revision`, `EditLease`, `CapabilityPolicy`, `ApprovalRecord`, `ActionLogEntry`, and `PluginManifest` |
| `a11y`            | Deterministic `AccessibilityTree`, `AccessibleNode`, `Role`, and `State` derived from `SemanticTree`                                                                                                                    |
| `native_control`  | Cross-platform native control descriptors shared across desktop/mobile hosts with dual-check stale write-back guard (`mount_instance_id` + monotonic sequence/revision)                                                 |
| `native_island`   | Mobile & HarmonyOS dual-mode Native View Island hybrid composition protocol (`IslandCompositionMode`) with zero OS SDK dependencies                                                                                    |
| `os_capabilities` | Six-platform native OS capabilities protocol (`OsCapabilityHost`, `os.*` namespaces, structured error codes, and deterministic `MemoryOsCapabilities`)                                                                  |
| `hardware`        | Embedded display target specifications (`DisplayTarget`, `PixelFormat`, `DisplayRotation`), hardware input events, and bridge status contracts                                                                          |

## Feature Flags

| Feature  | Default | Dependencies                                         | Description                                                                                                      |
| -------- | ------- | ---------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `schema` | Off     | `schemars`                                           | Enables `schemars::JsonSchema` derives on semantic and agent contract types for JSON Schema Draft 2020-12 export |
| `icu4x`  | Off     | `fixed_decimal`, `icu_decimal`, `icu_locale_core`    | Enables ICU4X locale-aware decimal formatting inside `i18n`                                                      |

## Usage

```rust
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use serde_json::json;

let mut builder = SemanticTreeBuilder::new();
let root = builder
    .set_root(
        SemanticNodeDraft::new(SemanticKey::new("demo.app")?, SemanticRole::Document)
            .with_label("Demo App"),
    )?;

builder.add_child(
    root,
    SemanticNodeDraft::new(SemanticKey::new("demo.app/save")?, SemanticRole::Button)
        .with_label("Save")
        .with_action(
            ActionBinding::new("demo.save")
                .with_trigger("press")
                .with_default_params(json!({})),
        ),
)?;

let tree = builder.build()?;
assert!(tree.get_by_key(&SemanticKey::new("demo.app/save")?).is_some());
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Testing

```bash
# Default features
cargo test -p ironside-core --locked

# With JSON Schema derives enabled
cargo test -p ironside-core --features schema --locked
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
