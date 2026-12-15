import type { DocPage } from "./types"

export const DOC_PAGES_EN: DocPage[] = [
  {
    slug: "getting-started",
    group: "getting-started",
    order: 1,
    tag: "01 // QUICK START",
    title: "Quick Start & Requirements",
    summary: "Install Rust 1.85 (Edition 2024) and run desktop GPU, macOS Native Island and Terminal examples.",
    sections: [
      {
        id: "requirements",
        heading: "Toolchain requirements",
        paragraphs: [
          "Ironside targets Rust 1.85 with Rust Edition 2024 and Cargo resolver 3. Clone the workspace and run examples directly through Cargo without Node, WebView or bundler setup.",
        ],
        bullets: [
          "Workspace version: 0.3.1 (Apache-2.0 license)",
          "Minimum Rust version: 1.85 (pinned in rust-toolchain.toml)",
          "Desktop GPU backend requires a wgpu-capable graphics adapter (Metal, Vulkan or DirectX 12)",
          "Terminal backend runs in any standard ANSI terminal via crossterm",
        ],
      },
      {
        id: "run-examples",
        heading: "Run the built-in examples",
        paragraphs: [
          "All four reference examples live inside crates/ui/examples/ and share platform-agnostic components from ironside-ui.",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `# Minimal component mount
cargo run -p ironside-ui --example hello-world

# Interactive Terminal Todo List (crossterm + CellBuffer)
cargo run -p ironside-ui --example todo-list

# Desktop GPU Todo List (wgpu + cosmic-text)
cargo run -p ironside-ui --example todo-list-gpu

# macOS hybrid rendering demo (GPU + AppKit Native View Island)
cargo run -p ironside-ui --example native-island-macos`,
        },
      },
      {
        id: "first-component",
        heading: "Define your first component",
        paragraphs: [
          "Components implement the Component trait and read state from Signal handles. Any signal read during build subscribes that component instance for minimal rebuilds.",
        ],
        code: {
          filename: "crates/ui/examples/hello-world.rs",
          lang: "rust",
          code: `use ironside_ui::*;

struct HelloWorld {
    count: Signal<usize>,
}

impl Component for HelloWorld {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {}", count)),
            WidgetNode::container(vec![WidgetNode::text("Hello, Ironside!")]),
        ])
    }
}

fn main() {
    let _app = Application::new().with_component(HelloWorld { count: signal(0) });
}`,
        },
      },
    ],
  },
  {
    slug: "architecture",
    group: "core-architecture",
    order: 2,
    tag: "02 // WORKSPACE",
    title: "Five-Layer Flat Workspace",
    summary: "Nine crates organized by functional domain with strict top-down dependencies and zero lateral coupling.",
    sections: [
      {
        id: "layer-model",
        heading: "Unidirectional dependency layers",
        paragraphs: [
          "Every crate in crates/* belongs to one of five strict layers. Lower layers never depend on upper layers, and Layer 4 backends and platform hosts never depend on one another.",
        ],
        table: {
          headers: ["Layer", "Crates", "Responsibilities", "Published"],
          rows: [
            ["Layer 1", "ironside-reactivity", "Zero-dependency Signal, ReadSignal, WriteSignal and Observer kernel", "Yes"],
            [
              "Layer 2",
              "ironside-core",
              "Pure types, geometry, style, component, widget, RenderScene, Renderer trait, text, a11y",
              "Yes",
            ],
            [
              "Layer 3",
              "ironside-engine",
              "Runtime reconciliation, focus & bubbling, Taffy layout, Hit Test, SceneBuilder, memory_renderer",
              "Yes",
            ],
            [
              "Layer 4",
              "ironside-platform, render-gpu, render-terminal, plugins",
              "OS windowing & Native View Island, wgpu + cosmic-text, crossterm CellBuffer, plugin runtime",
              "3 of 4",
            ],
            [
              "Layer 5",
              "ironside-ui, ironside-xtask",
              "DesktopHost, mobile AppController, shared TodoApp examples and cargo release CLI",
              "No",
            ],
          ],
        },
      },
      {
        id: "module-rules",
        heading: "File organization and coding standards",
        bullets: [
          "Every production Rust source file in crates/*/src/**/*.rs stays at or below 500 lines.",
          "Multi-file functional modules live in cohesive subdirectories (<module>/mod.rs + submodules).",
          "Unit tests for a module live in sibling tests.rs or <file>_tests.rs without #[path] attributes.",
          "Unsafe code triggers workspace lint warnings (#![warn(unsafe_code)]).",
        ],
      },
    ],
  },
  {
    slug: "reactivity",
    group: "core-architecture",
    order: 3,
    tag: "03 // REACTIVITY",
    title: "Reactive Kernel & Runtime",
    summary: "Standalone zero-dependency Signal and Observer primitives paired with widget reconciliation.",
    sections: [
      {
        id: "signals",
        heading: "Signal and Observer kernel",
        paragraphs: [
          "ironside-reactivity carries zero external dependencies and zero internal workspace dependencies, allowing distribution as an independent state library per ADR-002.",
        ],
        bullets: [
          "Signal<T>: owns reactive value storage with ergonomic cloneable handles.",
          "ReadSignal<T> and WriteSignal<T>: split read and write capabilities across component boundaries.",
          "Observer and Subscription: register fine-grained listeners and release subscriptions cleanly on unmount.",
        ],
      },
      {
        id: "reconciliation",
        heading: "Widget Tree reconciliation and events",
        paragraphs: [
          "ironside-engine mounts Components into a semantic Widget Tree, tracks identity across updates, manages keyboard focus and dispatches bubbling pointer and key events.",
        ],
        code: {
          filename: "crates/ui/src/todo_app/mod.rs",
          lang: "rust",
          code: `let all_items = self.state.items.get();
let active_filter = self.state.filter.get();
let remaining = all_items.iter().filter(|item| !item.completed).count();`,
        },
      },
    ],
  },
  {
    slug: "backends",
    group: "rendering-host",
    order: 4,
    tag: "04 // RENDERERS",
    title: "GPU, Native Island & Terminal Backends",
    summary: "How one RenderScene drives wgpu surfaces, platform OS controls and crossterm CellBuffers.",
    sections: [
      {
        id: "gpu-renderer",
        heading: "GPU renderer (wgpu + cosmic-text)",
        paragraphs: [
          "ironside-render-gpu is the default desktop and mobile rendering backend. It translates RenderScene geometry, clipping, rounded borders and cosmic-text glyph runs onto wgpu HiDPI surfaces with custom WGSL shaders.",
        ],
        bullets: [
          "Headless primitive and text tests run directly in CI via wgpu adapters.",
          "Redraw scheduling follows ADR-004 for event-driven low-idle frame updates.",
          "MemoryRenderer in ironside-engine provides deterministic headless contract verification.",
        ],
      },
      {
        id: "shader-system",
        heading: "Shader system architecture (WGSL, Slang & SPIR-V)",
        paragraphs: [
          "Ironside structures shader authoring and execution into three layers—Source, Intermediate and Runtime—with WGSL as the primary language, optional Slang for cross-platform advanced shaders, and Naga / SPIR-V reflection driving independent Graphics, Compute and Ray Tracing pipelines.",
        ],
        table: {
          headers: ["Layer", "Formats / Components", "Role"],
          rows: [
            [
              "Source Layer",
              "WGSL (.wgsl, primary), GLSL (.vert/.frag/.geom/.tesc/.tese/.comp), HLSL (.hlsl), Slang (.slang, optional)",
              "Authoring formats and shared includes (.inc, .glslinc, .shader, .material)",
            ],
            [
              "Intermediate Layer",
              "SPIR-V (.spv), DXIL (.dxil)",
              "Portable Vulkan / DX12 binary IR compiled via Naga or Slang Compiler",
            ],
            [
              "Runtime Layer",
              "Shader Modules, Naga / SPIR-V Reflection, Pipeline Layout, Graphics / Compute / Ray Tracing Pipelines, Cache",
              "Independent pipeline management with compiled artifact and Pipeline Cache",
            ],
          ],
        },
      },
      {
        id: "native-island",
        heading: "Native View Island",
        paragraphs: [
          "When an application needs native OS controls such as IME text inputs, system pickers or platform web/media views, ironside-platform mounts real OS widgets into clipped Z-order slots computed by Taffy (ADR-0011).",
        ],
        table: {
          headers: ["Platform", "Host Toolkit", "Status"],
          rows: [
            ["macOS", "AppKit (objc2-app-kit)", "Experimental · runnable demo"],
            ["Windows", "Win32 HWND", "Experimental · cross-checked"],
            ["Linux", "Wayland / X11", "Experimental · cross-checked"],
            ["Android / iOS / HarmonyOS", "Android Views / UIKit / ArkUI", "Experimental · thin shells"],
          ],
        },
      },
      {
        id: "terminal-renderer",
        heading: "Terminal Cell renderer (crossterm)",
        paragraphs: [
          "ironside-render-terminal is a first-class Layer 4 backend. It measures text with unicode-width, rasterizes styled widgets into a 2D CellBuffer and flushes minimal ANSI diffs through crossterm.",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `cargo run -p ironside-ui --example todo-list`,
        },
      },
    ],
  },
  {
    slug: "plugins",
    group: "rendering-host",
    order: 5,
    tag: "05 // EXTENSIBILITY",
    title: "Plugin System & Mobile Shells",
    summary: "Formal runtime plugin manifests, capability permissions and mobile AppController thin shells.",
    sections: [
      {
        id: "plugin-runtime",
        heading: "Plugin API, manifest and host runtime",
        paragraphs: [
          "ironside-plugins isolates third-party extensions behind explicit manifests, named extension points and capability grants (UI, file, network) registered with the host Extension Registry.",
        ],
        bullets: [
          "api.rs: host service traits and contribution registration contracts",
          "manifest.rs: structured plugin manifest parsing and capability declarations",
          "runtime.rs: host lifecycle management for loading, initializing and unloading plugins",
        ],
      },
      {
        id: "mobile-shells",
        heading: "Mobile AppController bridge",
        paragraphs: [
          "platform-shells/ provides thin native host templates for Android, iOS and HarmonyOS that forward lifecycle, input and surface callbacks into ironside-ui's AppController.",
        ],
      },
    ],
  },
  {
    slug: "glossary",
    group: "reference",
    order: 6,
    tag: "06 // GLOSSARY",
    title: "Domain Glossary",
    summary: "Canonical definitions for Component, Widget Tree, RenderScene, SceneBuilder and Platform Host.",
    sections: [
      {
        id: "core-terms",
        heading: "Core framework terms",
        table: {
          headers: ["Term", "Definition"],
          rows: [
            ["Component", "A developer-defined composable Rust unit specifying properties, Signal state and build logic."],
            ["Widget", "A component instance mounted in the Widget Tree and managed by the Engine runtime."],
            ["Layout Engine", "Taffy-backed geometry solver computing positions and sizes from layout constraints."],
            ["RenderScene", "Backend-agnostic visual command list: geometry, clips, transforms, colors and text runs."],
            ["SceneBuilder", "Translates a styled Widget Tree and computed Taffy geometry into a RenderScene."],
            ["Native View Island", "An OS-native control embedded into a GPU-rendered surface at Taffy-computed coordinates."],
            ["CellBuffer", "2D character cell grid diffed and flushed to terminals by ironside-render-terminal."],
          ],
        },
      },
    ],
  },
  {
    slug: "adrs",
    group: "reference",
    order: 7,
    tag: "07 // DECISIONS",
    title: "Architecture Decision Records",
    summary: "Complete index of ADR-001 through ADR-012 stored under docs/adr/ in the repository.",
    sections: [
      {
        id: "adr-catalog",
        heading: "ADR-001 to ADR-012 index",
        paragraphs: [
          "Every major architectural boundary in Ironside is recorded in docs/adr/ with rationale and tradeoffs.",
        ],
        table: {
          headers: ["ADR", "Title", "Source File"],
          rows: [
            ["ADR-001", "Widget Tree, Layer Tree and RenderScene separation", "docs/adr/001-widget-tree-layer-tree-render-scene.md"],
            ["ADR-002", "Async reactivity and independent kernel", "docs/adr/002-async-reactivity.md"],
            ["ADR-003", "Plugin system technology and runtime boundaries", "docs/adr/003-plugin-system-technology.md"],
            ["ADR-004", "GPU renderer redraw strategy", "docs/adr/004-gpu-renderer-redraw.md"],
            ["ADR-005", "Terminal renderer first-class design", "docs/adr/005-terminal-renderer.md"],
            ["ADR-006", "Runtime theme switching", "docs/adr/006-theme-runtime-switch.md"],
            ["ADR-007", "Comparison with existing Rust and cross-platform frameworks", "docs/adr/007-comparison-with-existing-frameworks.md"],
            ["ADR-008", "Proof-of-concept validation plan", "docs/adr/008-poc-validation-plan.md"],
            ["ADR-009", "Self-contained styled widget tree", "docs/adr/0009-self-contained-styled-widget-tree.md"],
            ["ADR-010", "Renderer host boundaries and terminal backend", "docs/adr/0010-renderer-host-boundaries-and-terminal-backend.md"],
            ["ADR-011", "Native Island Z-order and mobile AppController", "docs/adr/0011-native-island-zorder-and-mobile-app-controller.md"],
            ["ADR-012", "Flat 9-crate workspace consolidation", "docs/adr/0012-flat-workspace-consolidation.md"],
          ],
        },
      },
    ],
  },
  {
    slug: "release",
    group: "reference",
    order: 8,
    tag: "08 // RELEASE",
    title: "CI Quality Gates & cargo release",
    summary: "Run full workspace checks locally and publish six core crates in topological order.",
    sections: [
      {
        id: "quality-gates",
        heading: "Pre-commit quality gates",
        paragraphs: [
          "Platform-gated Native View Island modules for Linux and Windows are verified via cross-target Clippy alongside native workspace checks.",
        ],
        code: {
          filename: "ci-gates.sh",
          lang: "bash",
          code: `cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked
cargo build -p ironside-ui --examples --locked`,
        },
      },
      {
        id: "release-cli",
        heading: "Automated release CLI (crates/xtask)",
        paragraphs: [
          "The zero-dependency ironside-xtask binary orchestrates version bumps, Cargo.lock sync, full gates and GitHub Actions crates.io publishing for six core crates: ironside-reactivity, ironside-core, ironside-engine, ironside-platform, ironside-render-gpu and ironside-render-terminal.",
        ],
        code: {
          filename: "release.sh",
          lang: "bash",
          code: `# Local dry run (bumps, syncs lockfile, runs all gates & publish dry-run, then restores)
cargo release 0.3.2 --dry-run

# Full release (bump -> gates -> commit -> tag v0.3.2 -> push to trigger GitHub Actions)
cargo release 0.3.2 --push`,
        },
      },
    ],
  },
]
