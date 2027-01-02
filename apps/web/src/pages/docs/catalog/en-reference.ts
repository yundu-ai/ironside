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
          "Runnable examples live in crates/widget/tests/ui_test_seam_examples.rs.",
        ],
      },
      {
        id: "shader-system",
        heading: "GPU rendering pipeline (WGSL & wgpu)",
        paragraphs: [
          "Ironside's GPU backend (`ironside-render-gpu`) is built directly on `wgpu` with pure WGSL shaders, linear/sRGB color management, 4x MSAA, rounded SDF clip masks, pure-Rust GPU vector tessellation (`tessellate` with `tiny-skia` software fallback), persistent vertex/instance buffer pools, ROI Dual-Kawase backdrop blur, and a 64px-bucketed layer pool.",
        ],
        table: {
          headers: ["Stage", "Implementation", "Role"],
          rows: [
            [
              "Shading",
              "Pure WGSL (`shader.wgsl`) compiled by wgpu / Naga",
              "Solid shapes, gradients, rounded SDF clips, textured quads, glyph atlas & ROI backdrop blur",
            ],
            [
              "Text & Atlas",
              "cosmic-text + 512-entry LRU shaping cache + Skyline LRU glyph atlas",
              "Subpixel-aligned text layout, font fallback chains, and bounded GPU atlas memory",
            ],
            [
              "Backends",
              "Metal (macOS/iOS), Vulkan (Linux/Android/Windows), DX12 (Windows)",
              "Cross-platform hardware-accelerated rendering with zero Web runtime",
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
            ["macOS", "AppKit (objc2-app-kit) Delegate & Custom Island", "Verified · Metal CI & golden baseline"],
            ["Windows", "Win32 HWND & Custom Island", "Verified · DX12 CI & cross-checked"],
            ["Linux", "Wayland / X11 Custom Island + D-Bus", "Verified · Vulkan/lavapipe CI"],
            ["HarmonyOS", "ArkUI XComponent (N-API + C-API)", "Verified · device-verified ABI & host pipeline"],
            ["iOS", "UIKit (58-symbol C-FFI, Metal 120Hz)", "Partial · simulator CI & XCFramework pipeline"],
            ["Android", "Android Views (58-symbol C-FFI + JNI)", "Scaffold · ABI parity & Gradle build scripts"],
            [
              "Web Browser / DOM",
              "Unsupported for production (wasm-debug-host dev debug only)",
              "Unsupported · Native Atom AOT boundary",
            ],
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
          "api/: host service traits and contribution registration contracts",
          "manifest/: structured plugin manifest parsing aligned with ironside-core::agent capabilities",
          "runtime/: host lifecycle management enforcing unified Default-Deny Capability checks",
          "wasm/: optional Wasmtime sandbox host isolating untrusted plugin execution",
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
            [
              "Native Atom",
              "Finest-grained native rendering and interaction primitive across the seven native platforms (six native OS platforms + Embedded MCU; GPU/embedded draw primitives + OS native control atoms); any future web-like declarative frontend must lower AOT at compile time into Native Atom binaries with zero runtime WebView or DOM (ADR-026).",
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
    summary: "Index of foundational architecture decisions (ADR-001 through ADR-031; full ADR archive preserved in Git history at 3856a9a).",
    sections: [
      {
        id: "adr-catalog",
        heading: "ADR-001 to ADR-031 index",
        paragraphs: [
          "Every major architectural boundary in Ironside is recorded with rationale, options considered and consequences. Historical docs/adr/*.md paths listed below are Git archive paths at commit 3856a9a rather than working-tree files.",
        ],
        table: {
          headers: ["ADR", "Title", "Git Archive (3856a9a)"],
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
              "External contract standards baseline & five-layer workspace topology",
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
              "WebAssembly support: headless WASI & development debug only (production browser host superseded by ADR-024 / ADR-026)",
              "docs/adr/0018-webassembly-support.md",
            ],
            [
              "ADR-019",
              "Debug Mode, zero-residue release stripping, and Inspector",
              "docs/adr/0019-debug-mode-and-inspector.md",
            ],
            [
              "ADR-020",
              "Agent Skills, unified `is` CLI, and MCP 2026-07-28 upgrade",
              "docs/adr/0020-skills-cli-and-mcp-2026-07-28.md",
            ],
            [
              "ADR-021",
              "GPU resource pooling, ROI Dual-Kawase blur, glyph atlas, and linear sRGB pipeline",
              "docs/adr/0021-gpu-resource-pooling-and-compositing-pipeline.md",
            ],
            [
              "ADR-022",
              "Reactivity graph ergonomics and retained per-widget component state",
              "docs/adr/0022-reactivity-ergonomics-and-retained-component-state.md",
            ],
            [
              "ADR-023",
              "Cross-platform host decoupling, mobile coordinate invariants, and verified feature matrix",
              "docs/adr/0023-cross-platform-decoupling-and-verified-feature-matrix.md",
            ],
            [
              "ADR-024",
              "Pure-native six-platform boundary and production cross-platform architecture",
              "docs/adr/0024-native-six-platform-boundary-and-production-architecture.md",
            ],
            [
              "ADR-025",
              "iOS native production host, ProMotion 120Hz, and XCFramework device pipeline",
              "docs/adr/0025-ios-native-production-host-and-device-pipeline.md",
            ],
            [
              "ADR-026",
              "Production zero WebView/DOM gate, dev-only WASM debug, and Web DOM AOT to Native Atom",
              "docs/adr/0026-web-dom-aot-to-native-atom-and-zero-webview-production-gate.md",
            ],
            [
              "ADR-027",
              "Six native platforms zero-subprocess OS integration, single-source ABI, and packaging gates",
              "docs/adr/0027-six-native-platforms-os-integration-and-abi-gates.md",
            ],
            [
              "ADR-028",
              "Android and HarmonyOS native device pipelines, system CJK font discovery, and promotion gates",
              "docs/adr/0028-android-and-harmonyos-native-device-pipelines.md",
            ],
            [
              "ADR-029",
              "Decoupled render submission thread, persistent GPU PipelineCache, dirty-rect diff, and CPU SoftwareRenderer",
              "docs/adr/0029-decoupled-render-thread-pipeline-cache-and-software-renderer.md",
            ],
            [
              "ADR-030",
              "Declarative single-source cross-language ABI codegen (xtask bindgen & __counted_by)",
              "docs/adr/0030-declarative-cross-language-abi-codegen.md",
            ],
            [
              "ADR-031",
              "Six-platform zero-copy hardware media pipeline and governed desktop auto-update",
              "docs/adr/0031-zero-copy-hardware-media-and-desktop-auto-update.md",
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
        heading: "ADR-014: External Contract Standards & Five-Layer Workspace Topology",
        paragraphs: [
          "Establishes the five-layer unidirectional workspace topology (now 22 workspace crates with 19 publishable packages) while locking authoritative standards for external contracts: JSON Schema Draft 2020-12, JSON-RPC 2.0 / MCP 2026-07-28, WAI-ARIA 1.2/1.3 & WHATWG semantic taxonomy, RFC 6902 JSON Patch and POSIX / clig.dev CLI conventions.",
        ],
      },
      {
        id: "adr-024-026-summary",
        heading: "ADR-024, ADR-026 & ADR-044: Seven Native Platforms, Zero WebView & Native Atom AOT",
        paragraphs: [
          "Restricts production GUI targets strictly to Windows, macOS, Linux, Android, iOS, HarmonyOS and Embedded MCU (ESP32) plus Terminal and Headless. Production Web browser delivery is unsupported, wasm-debug-host is isolated behind an opt-in dev feature, ironside-xtask enforces zero Web DOM/WebView dependencies and artifacts, and any future web-like declarative frontend must compile AOT into Native Atom native binaries.",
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
    summary: "Run unified 22-crate workspace verification gates locally (single source with GitHub Actions release.yml) and inspect all 19 crates published to crates.io.",
    sections: [
      {
        id: "quality-gates",
        heading: "Pre-commit & unified release gates",
        paragraphs: [
          "Local `cargo release <version> --dry-run` and GitHub Actions `release.yml` share the exact same `cargo xtask verify-release` single source of truth covering formatting, 8/8 zero-residue architecture audit, multi-target Clippy (host + Linux/Windows + WASM), minimal slice guards, full workspace + wasm32-wasip2 + optional-feature tests, examples, ABI bindgen drift checks and crates.io dry-run packaging.",
        ],
        code: {
          filename: "ci-gates.sh",
          lang: "bash",
          code: `# Fast 8/8 architecture, zero-residue & structure audit
cargo xtask audit

# One-command local CI gates mirroring ci.yml and web.yml
cargo gate:crates
cargo gate:web
cargo gate:all

# Full unified release verification (identical to GitHub Actions release.yml)
cargo run -p ironside-xtask --locked -- verify-release --allow-dirty`,
        },
      },
      {
        id: "published-crates",
        heading: "Published crates.io packages",
        paragraphs: [
          "Nineteen publishable crates publish to crates.io in topological layer order: ironside-reactivity, ironside-debug, ironside-core, ironside-kernel, ironside-engine, ironside-platform, ironside-plugins, ironside-updater, ironside-render-embedded, ironside-render-gpu, ironside-render-pdf, ironside-render-software, ironside-render-terminal, ironside-widget-macros, ironside-widget, ironside-protocol, ironside, ironside-devtools and ironside-cli. Three workspace-only crates (ironside-testing, ironside-ui and ironside-xtask) opt out via publish = false.",
        ],
        code: {
          filename: "package-check.sh",
          lang: "bash",
          code: `# Verify crates.io packaging across all 19 publishable crates
cargo publish --workspace --dry-run --locked`,
        },
      },
    ],
  },
]
