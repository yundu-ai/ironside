import type { DocPage } from "./types"

export const DOC_PAGES_EN_REFERENCE: DocPage[] = [
  {
    slug: "backends",
    group: "rendering-host",
    order: 5,
    tag: "05 // RENDERERS",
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
          "Headless primitive and text tests run directly in CI via wgpu adapters (with Mesa Lavapipe on Linux).",
          "Redraw scheduling follows ADR-004 with EventLoopProxy external wakeup for Agent Kernel updates.",
          "MemoryRenderer in ironside-engine provides deterministic headless contract verification.",
        ],
      },
      {
        id: "ui-test-seam",
        heading: "Headless UI Testing Seam (UiTestHarness)",
        paragraphs: [
          "ironside_widget::UiTestHarness is the official headless testing seam replacing SSR snapshot tests. Mount any Component under a fixed logical viewport, inject pointer, keyboard or IME events, and assert against projected SemanticTree roles or RenderScene draw calls without a GPU or OS window.",
        ],
        bullets: [
          "Covers text input & IME commit, multi-select DataTable assertions, and modal dialog open/dismiss flows.",
          "Runnable examples live in crates/widget/tests/ui_test_seam_examples.rs and docs/testing-ui-seam.md.",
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
          "When an application needs native OS controls such as IME text inputs, system pickers or user-supplied plugin views, ironside-platform mounts real OS widgets into clipped Z-order slots computed by Taffy (ADR-011 & ADR-013).",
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
          "ironside-render-terminal is a first-class Layer 4 backend. It measures text with unicode-width, rasterizes styled widgets into a 2D CellBuffer, flushes minimal ANSI diffs through crossterm, and supports external wakeup channels for attached Agent Kernels.",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `cargo run -p ironside-ui --example todo-agent -- --terminal`,
        },
      },
    ],
  },
  {
    slug: "plugins",
    group: "rendering-host",
    order: 6,
    tag: "06 // EXTENSIBILITY",
    title: "Plugin System & Mobile Shells",
    summary:
      "Formal runtime plugin manifests, unified Default-Deny Capability permissions and mobile AppController thin shells.",
    sections: [
      {
        id: "plugin-runtime",
        heading: "Plugin API, manifest and unified Capability runtime",
        paragraphs: [
          "ironside-plugins isolates third-party extensions behind explicit manifests, named extension points and the same Default-Deny Capability contract shared with ironside-kernel.",
        ],
        bullets: [
          "api.rs: host service traits and contribution registration contracts",
          "manifest.rs: structured plugin manifest parsing aligned with ironside-core::agent capabilities",
          "runtime.rs: host lifecycle management enforcing unified Default-Deny Capability checks",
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
    order: 7,
    tag: "07 // GLOSSARY",
    title: "Domain Glossary",
    summary:
      "Canonical definitions for Agent Kernel, Semantic Tree, Action governance primitives, Component, RenderScene and Platform Host.",
    sections: [
      {
        id: "agent-terms",
        heading: "Agent Kernel & Semantic Interaction terms",
        table: {
          headers: ["Term", "Definition"],
          rows: [
            [
              "Agent Kernel",
              "Model-agnostic, headless deterministic state and interaction core owning the Semantic Tree, Actions, Capabilities and Approvals.",
            ],
            [
              "Semantic Tree",
              "Renderer- and geometry-independent unified semantic source of truth with 8 standard node families serving Agents, automation and accessibility.",
            ],
            [
              "SemanticKey",
              "Declarative stable semantic path identifier for deterministic addressing across rebuilds and sessions.",
            ],
            [
              "Actor",
              "Identity initiating an observation or Action (Human, Agent, System or Plugin) for attribution, concurrency and auditing.",
            ],
            [
              "Action",
              "Typed, schema-validated semantic operation carrying Actor attribution; the single formal entry point mutating Agent Kernel state.",
            ],
            [
              "Revision",
              "Monotonically increasing state version incremented on each committed Action for optimistic concurrency and incremental patches.",
            ],
            [
              "EditLease",
              "Soft TTL lease claimed by a rendering surface for a node a human is actively editing to prevent silent concurrent overwrites.",
            ],
            [
              "Capability",
              "Default-Deny permission unit shared by Agent Kernel and Plugin runtimes bounding observable subtrees and invocable Actions.",
            ],
            [
              "Approval",
              "Native pending confirmation record and state machine created when a high-risk Action triggers a confirmation Capability policy.",
            ],
            [
              "Action Log",
              "Revision-ordered deterministic audit and replay log supporting NDJSON import/export and disconnect catch-up.",
            ],
            [
              "KernelApp",
              "UI-independent semantic-first application definition with typed Action handlers and Semantic Tree projection.",
            ],
            [
              "Protocol Adapter",
              "Standards-based boundary layer (ironside-protocol) validating and mapping JSON Schema 2020-12, MCP and CLI requests.",
            ],
            [
              "MediaTrack",
              "Timed track metadata (captions, chapters, audio descriptions) attached to media semantic nodes.",
            ],
            [
              "VectorGraphic",
              "Structured vector primitives with semantic metadata inspectable by AI Agents and rendered across backends.",
            ],
          ],
        },
      },
      {
        id: "core-terms",
        heading: "Core UI & rendering terms",
        table: {
          headers: ["Term", "Definition"],
          rows: [
            [
              "Component",
              "A developer-defined composable Rust unit specifying properties, Signal state and build logic.",
            ],
            ["Widget", "A component instance mounted in the Widget Tree and managed by the Engine runtime."],
            ["Layout Engine", "Taffy-backed geometry solver computing positions and sizes from layout constraints."],
            ["RenderScene", "Backend-agnostic visual command list: geometry, clips, transforms, colors and text runs."],
            ["SceneBuilder", "Translates a styled Widget Tree and computed Taffy geometry into a RenderScene."],
            [
              "Native View Island",
              "An OS-native control embedded into a GPU-rendered surface at Taffy-computed coordinates.",
            ],
            ["CellBuffer", "2D character cell grid diffed and flushed to terminals by ironside-render-terminal."],
          ],
        },
      },
    ],
  },
  {
    slug: "adrs",
    group: "reference",
    order: 8,
    tag: "08 // DECISIONS",
    title: "Architecture Decision Records",
    summary: "Complete index of ADR-001 through ADR-018 stored under docs/adr/ in the repository.",
    sections: [
      {
        id: "adr-catalog",
        heading: "ADR-001 to ADR-018 index",
        paragraphs: [
          "Every major architectural boundary in Ironside is recorded in docs/adr/ with rationale, options considered and consequences.",
        ],
        table: {
          headers: ["ADR", "Title", "Source File"],
          rows: [
            [
              "ADR-001",
              "Widget Tree, Layer Tree and RenderScene separation",
              "docs/adr/001-widget-tree-layer-tree-render-scene.md",
            ],
            ["ADR-002", "Async reactivity and independent kernel", "docs/adr/002-async-reactivity.md"],
            ["ADR-003", "Plugin system technology and runtime boundaries", "docs/adr/003-plugin-system-technology.md"],
            ["ADR-004", "GPU renderer redraw strategy", "docs/adr/004-gpu-renderer-redraw.md"],
            ["ADR-005", "Terminal renderer first-class design", "docs/adr/005-terminal-renderer.md"],
            ["ADR-006", "Runtime theme switching", "docs/adr/006-theme-runtime-switch.md"],
            [
              "ADR-007",
              "Comparison with existing Rust and cross-platform frameworks",
              "docs/adr/007-comparison-with-existing-frameworks.md",
            ],
            ["ADR-008", "Proof-of-concept validation plan", "docs/adr/008-poc-validation-plan.md"],
            ["ADR-009", "Self-contained styled widget tree", "docs/adr/0009-self-contained-styled-widget-tree.md"],
            [
              "ADR-010",
              "Renderer host boundaries and terminal backend",
              "docs/adr/0010-renderer-host-boundaries-and-terminal-backend.md",
            ],
            [
              "ADR-011",
              "Native Island Z-order and mobile AppController",
              "docs/adr/0011-native-island-zorder-and-mobile-app-controller.md",
            ],
            [
              "ADR-012",
              "Flat 9-crate workspace consolidation (superseded by ADR-014)",
              "docs/adr/0012-flat-workspace-consolidation.md",
            ],
            [
              "ADR-013",
              "Agent-First headless deterministic kernel, Semantic Tree & Sans-I/O concurrency",
              "docs/adr/0013-agent-first-headless-kernel-and-semantic-tree.md",
            ],
            [
              "ADR-014",
              "External contract standards baseline & 11-crate five-layer workspace topology",
              "docs/adr/0014-external-contract-standards-and-workspace-topology.md",
            ],
            [
              "ADR-015",
              "App component API, the ironside-widget control library, and widget semantic projection",
              "docs/adr/0015-app-component-api-and-controls-ownership.md",
            ],
            [
              "ADR-016",
              "Input event model: pointer lifecycle, wheel, IME, drag and drop, shortcuts, and clipboard",
              "docs/adr/0016-input-event-model.md",
            ],
            [
              "ADR-017",
              "Overlay stack, absolute positioning, and anchored placement",
              "docs/adr/0017-overlay-stack-and-layering.md",
            ],
            [
              "ADR-018",
              "WebAssembly support: headless layers, browser host, and WASI components",
              "docs/adr/0018-webassembly-support.md",
            ],
          ],
        },
      },
      {
        id: "adr-013-summary",
        heading: "ADR-013: Agent-First Headless Kernel & Unified Semantic Tree",
        paragraphs: [
          "Establishes humans and AI Agents as co-equal first-class actors by introducing the model-agnostic Sans-I/O Agent Kernel, replacing isolated accessibility trees with the unified 8-family Semantic Tree, and funneling all mutations through Action, Revision, EditLease, Default-Deny Capability, Approval and Action Log.",
        ],
      },
      {
        id: "adr-014-summary",
        heading: "ADR-014: External Contract Standards & 11-Crate Workspace Topology",
        paragraphs: [
          "Evolves the workspace from 9 to 11 crates by adding ironside-kernel (Layer 3) and ironside-protocol (Layer 4), while locking authoritative standards for external contracts: JSON Schema Draft 2020-12, JSON-RPC 2.0 / MCP, WAI-ARIA 1.2/1.3 & WHATWG semantic taxonomy, RFC 6902 JSON Patch and POSIX / clig.dev CLI conventions.",
        ],
      },
    ],
  },
  {
    slug: "release",
    group: "reference",
    order: 9,
    tag: "09 // QUALITY GATES",
    title: "CI Quality Gates & Published Crates",
    summary: "Run full workspace checks locally and inspect the ten core crates published to crates.io.",
    sections: [
      {
        id: "quality-gates",
        heading: "Pre-commit quality gates",
        paragraphs: [
          "Platform-gated Native View Island modules for Linux and Windows are verified via three-target Clippy alongside workspace tests, example builds and apps/web frontend gates.",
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
        id: "published-crates",
        heading: "Published crates.io packages",
        paragraphs: [
          "Ten core crates publish to crates.io in topological layer order: ironside-reactivity, ironside-core, ironside-kernel, ironside-engine, ironside-platform, ironside-render-gpu, ironside-render-terminal, ironside-widget-macros, ironside-widget and ironside-protocol. ironside-plugins and ironside-ui remain workspace-only via publish = false.",
        ],
        code: {
          filename: "package-check.sh",
          lang: "bash",
          code: `# Verify crates.io packaging across all publishable crates
cargo publish --workspace --dry-run --locked`,
        },
      },
    ],
  },
]
