import type { DocPage } from "./types"

export const DOC_PAGES_EN_CORE: DocPage[] = [
  {
    slug: "getting-started",
    group: "getting-started",
    order: 1,
    tag: "01 // QUICK START",
    title: "Quick Start & Requirements",
    summary:
      "Install Rust 1.85 (Edition 2024) and run Headless Agent CLI/MCP, Desktop GPU, macOS Native Island and Terminal examples.",
    sections: [
      {
        id: "requirements",
        heading: "Toolchain requirements",
        paragraphs: [
          "Ironside targets Rust 1.85 with Rust Edition 2024 and Cargo resolver 3. Clone the workspace and run headless Agent Kernel or native UI examples directly through Cargo with zero WebView or bundler setup.",
        ],
        bullets: [
          "Workspace version: 0.8.1 (Apache-2.0 license)",
          "Minimum Rust version: 1.85 (declared via rust-version = \"1.85\" in root Cargo.toml; rust-toolchain.toml tracks stable)",
          "Headless Agent CLI and MCP stdio run with zero display or GPU dependency",
          "Desktop GPU backend requires a wgpu-capable graphics adapter (Metal, Vulkan or DirectX 12)",
          "Terminal backend runs in any standard ANSI terminal via crossterm",
        ],
      },
      {
        id: "run-examples",
        heading: "Run the built-in examples",
        paragraphs: [
          "Start with the lightweight public entry crate ironside (crates/ironside/examples/), or explore the full showcase examples inside the workspace-internal showcase crate ironside-ui (crates/ui/examples/) sharing cross-surface components and TodoKernelApp.",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `# Lightweight single-crate desktop counter (public ironside entry)
cargo run -p ironside --example counter --locked

# Minimal component mount (workspace-internal showcase crate ironside-ui)
cargo run -p ironside-ui --example hello-world

# Agent-First headless CLI observation (JSON Schema Draft 2020-12 output)
cargo run -p ironside-ui --example todo-agent -- --json observe

# MCP (JSON-RPC 2.0 stdio) server over TodoKernelApp
cargo run -p ironside-ui --example todo-agent -- --mcp-stdio

# Attach the same Agent Kernel to Terminal or Desktop GPU
cargo run -p ironside-ui --example todo-agent -- --terminal
cargo run -p ironside-ui --example todo-agent -- --gpu

# Interactive Terminal / Desktop GPU Todo List and macOS Native View Island
cargo run -p ironside-ui --example todo-list
cargo run -p ironside-ui --example todo-list-gpu
cargo run -p ironside-ui --example native-island-macos`,
        },
      },
      {
        id: "first-component",
        heading: "Define your first component",
        paragraphs: [
          "Prefer the rsx! proc-macro from ironside-widget-macros (re-exported via ironside::prelude::*) as the primary way to author declarative views—it compiles at build time with zero runtime overhead directly to native widget trees. Components implement the Component trait, read state from Copy Signal handles, and launch through run_window; any signal read during build subscribes that component instance for minimal rebuilds.",
        ],
        code: {
          filename: "crates/ironside/examples/counter.rs",
          lang: "rust",
          code: `use ironside::prelude::*;

struct Counter(Signal<usize>);

impl Component for Counter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>"Increment"</PrimaryButton>
                </Row>
                <Text muted>"Pure-native Ironside counter with default AccessKit."</Text>
            </Col>
        }
    }
}

fn main() {
    run_window("Ironside Counter", 420, 180, Counter(signal(0))).unwrap();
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
    title: "Five-Layer 22-Crate Architecture",
    summary:
      "Twenty-two workspace crates across five strict unidirectional layers targeting seven native platforms (Desktop, Mobile, HarmonyOS, Embedded MCU) plus Terminal and Headless, with zero production Web browser runtime.",
    sections: [
      {
        id: "layer-model",
        heading: "Unidirectional dependency layers",
        paragraphs: [
          "Every crate in crates/* belongs to one of five strict layers defined by ADR-013, ADR-014, ADR-019, ADR-020, ADR-024, ADR-029 and ADR-045 (grouping render backends under crates/render/* and optional extras under crates/extras/*). Lower layers depend solely on upper layers, and Layer 4 crates maintain zero lateral dependencies (only ironside-widget -> ironside-widget-macros is exempt per ADR-015).",
          "Production GUI targets are strictly seven native platforms (Windows, macOS, Linux, Android, iOS, HarmonyOS, and Embedded MCU) plus Terminal TUI and Headless CLI/MCP. Production Web browser delivery is explicitly unsupported: browser wasm-debug-host is opt-in dev debug only, and any future web-like declarative syntax lowers AOT at compile time to Native Atom native binaries (ADR-024 & ADR-026).",
        ],
        table: {
          headers: ["Layer", "Crates", "Responsibilities", "Published"],
          rows: [
            [
              "Layer 1",
              "ironside-reactivity, ironside-debug",
              "Zero-dependency Signal/Scope/Memo/Effect reactive kernel and zero-residue Debug Event + Reactivity/Cache/Storage/Network probe traits",
              "Yes (2/2)",
            ],
            [
              "Layer 2",
              "ironside-core",
              "Pure types, geometry, style (including Position::Sticky), System UI contracts (WindowInsets/SafeArea/SystemBars), CLDR i18n, unified Semantic Tree (8 families), Agent protocols, RenderScene and a11y projection",
              "Yes (1/1)",
            ],
            [
              "Layer 3",
              "ironside-kernel, ironside-engine",
              "Sans-I/O headless Agent Kernel (ironside-kernel) + reactive UI runtime, retained state, Taffy layout, native Sticky clamping, LazyAsset, Hit Test, SceneBuilder and memory_renderer (ironside-engine)",
              "Yes (2/2)",
            ],
            [
              "Layer 4",
              "platform, extras/updater, render/{gpu,software,pdf,embedded,terminal}, widget, widget-macros, plugins, protocol",
              "Optional winit-host & zero-subprocess OS services, standalone Ed25519+rustls updater, five render backends (wgpu, CPU tiny-skia, PDF 1.4, `#![no_std]` Embedded BinaryV1, crossterm), feature-gated widgets & `rsx!`, Wasmtime Capability plugins, and 22 JSON Schema 2020-12 / MCP 2026-07-28 adapters",
              "Yes (11/11)",
            ],
            [
              "Layer 5",
              "ironside, ironside-ui, ironside-devtools, ironside-testing, ironside-cli, ironside-xtask",
              "Single-crate public entry (`ironside`), showcase facade with 58-symbol mobile AppController (`ironside-ui`), live 7-panel Web DevTools/Perfetto/Inspector (`ironside-devtools`), headless TestHarness (`ironside-testing`), `is` CLI & `is mcp` (`ironside-cli`), and unified `verify-release` / 8/8 audit CLI (`ironside-xtask`)",
              "3 of 6",
            ],
          ],
        },
      },
      {
        id: "module-rules",
        heading: "File organization and coding standards",
        bullets: [
          "Every handwritten production Rust and frontend source file stays strictly at or below 500 lines.",
          "Multi-file functional modules live in cohesive subdirectories (<module>/mod.rs + submodules).",
          "Unit tests for a module live in sibling tests.rs or <file>_tests.rs without #[path] attributes.",
          "Unsafe code triggers workspace lint warnings (#![warn(unsafe_code)]).",
        ],
      },
    ],
  },
  {
    slug: "agent-kernel",
    group: "core-architecture",
    order: 3,
    tag: "03 // AGENT KERNEL",
    title: "Agent Kernel, Semantic Tree & Protocol Layer",
    summary:
      "Model-agnostic Sans-I/O Agent Kernel, unified Semantic Tree with 8 standard families, and standards-based MCP / JSON Schema / CLI adapters.",
    sections: [
      {
        id: "headless-kernel",
        heading: "Sans-I/O deterministic Agent Kernel (ironside-kernel)",
        paragraphs: [
          "ironside-kernel provides a model-agnostic, headless state and interaction core with zero graphics, window, terminal or network runtime bindings. Applications implement KernelApp and mutate state exclusively through typed, schema-validated Actions.",
        ],
        bullets: [
          "Single-writer Action pipeline advancing a monotonic Revision on every committed change.",
          "Optimistic concurrency via expected_revision plus soft TTL EditLease protecting active human input.",
          "Default-Deny Capability policy engine shared with ironside-plugins and native Approval state machine for high-risk Actions.",
          "Pluggable Action Log storage with RFC 6902 incremental patch catch-up and deterministic NDJSON replay.",
          "Optional runtime-agnostic async KernelHandle and external wakeup hooks for Terminal and Desktop GPU surfaces.",
        ],
      },
      {
        id: "semantic-tree",
        heading: "Unified Semantic Tree & 8 standard families",
        paragraphs: [
          "Defined in ironside-core::semantic, the Semantic Tree serves AI Agent perception, headless automation, terminal fallback and system accessibility projection from one canonical structure addressed by stable SemanticKey paths.",
        ],
        table: {
          headers: ["Family", "Coverage", "Highlights"],
          rows: [
            [
              "Document & Landmarks",
              "App regions, navigation, headings, banners",
              "Stable structural outline for summaries",
            ],
            ["Text & Inline", "Paragraphs, code, links, status badges", "Direct semantic text extraction"],
            [
              "Structured Data",
              "Lists, tables, trees, key-value records",
              "Collection collapse + paginated subtree queries",
            ],
            [
              "Forms & Interactive",
              "Buttons, inputs, toggles, selects, sliders",
              "Typed Actions + EditLease focus protection",
            ],
            [
              "Overlays & Live",
              "Dialogs, popovers, toasts, live alerts",
              "Priority announcements and approval surfaces",
            ],
            [
              "Media & MediaTrack",
              "Audio/video nodes + timed WebVTT tracks",
              "Agent & Terminal readable captions/chapters",
            ],
            [
              "VectorGraphic & Canvas",
              "Structured vector primitives + metadata",
              "Inspectable icons & charts across renderers",
            ],
            [
              "Island & Custom",
              "Native View Island + schema-typed Custom",
              "Bounded host interop with Draft 2020-12 contracts",
            ],
          ],
        },
      },
      {
        id: "protocol-adapters",
        heading: "Standards-based Protocol Adapters (ironside-protocol)",
        paragraphs: [
          "ironside-protocol isolates external validation and transport dependencies from the kernel while enforcing authoritative domain specifications locked in ADR-014.",
        ],
        bullets: [
          "JSON Schema Draft 2020-12: meta-schema verification and runtime parameter/output validation.",
          "JSON-RPC 2.0 & MCP (2026-07-28, with 2025-03-26 fallback): stdio, Unix socket, Win32 Named Pipe and Streamable HTTP /mcp servers exposing Semantic Tree resources, schema-typed tools and revision subscriptions.",
          "Headless CLI (POSIX / clig.dev): --json machine-readable stdout, stderr diagnostics, standard exit codes and NDJSON replay.",
        ],
      },
    ],
  },
  {
    slug: "reactivity",
    group: "core-architecture",
    order: 4,
    tag: "04 // REACTIVITY",
    title: "Reactive Kernel & UI Engine",
    summary:
      "Standalone zero-dependency Signal and Observer primitives paired with widget reconciliation, Taffy layout and semantic surface mapping.",
    sections: [
      {
        id: "signals",
        heading: "Signal and Observer kernel",
        paragraphs: [
          "ironside-reactivity carries zero external dependencies and zero internal workspace dependencies, allowing distribution as an independent state library per ADR-002. Subscriptions use an O(1) embedded doubly-linked slot table with merged SubscriberNode allocations.",
        ],
        bullets: [
          "Signal<T>: lightweight Copy generational arena handle that closures can capture directly without .clone().",
          "ReadSignal<T> and WriteSignal<T>: split read and write capabilities across component boundaries.",
          "Scope, Memo<T>, Effect & batch: structured lifetime disposal, glitch-free derived caches, reactive side effects and atomic multi-signal updates.",
          "with_observer & Subscription: re-entrancy-safe dependency tracking with strict FIFO notification and clean drop cancellation.",
        ],
      },
      {
        id: "reconciliation",
        heading: "Widget Tree reconciliation, layout & semantic surface",
        paragraphs: [
          "ironside-engine mounts Components into a Widget Tree, tracks identity across updates, computes incremental dirty-subtree Taffy layouts with half-open Hit Test, and maps KernelApp Semantic Trees to default or per-SemanticKey custom views.",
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
]
