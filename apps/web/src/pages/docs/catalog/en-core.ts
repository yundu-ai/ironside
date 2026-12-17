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
          "Workspace version: 0.4.0 (Apache-2.0 license)",
          "Minimum Rust version: 1.85 (pinned in rust-toolchain.toml)",
          "Headless Agent CLI and MCP stdio run with zero display or GPU dependency",
          "Desktop GPU backend requires a wgpu-capable graphics adapter (Metal, Vulkan or DirectX 12)",
          "Terminal backend runs in any standard ANSI terminal via crossterm",
        ],
      },
      {
        id: "run-examples",
        heading: "Run the built-in examples",
        paragraphs: [
          "All reference examples live inside crates/ui/examples/ and share platform-agnostic components and TodoKernelApp from ironside-ui.",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `# Minimal component mount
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
    title: "Five-Layer 12-Crate Architecture",
    summary:
      "Twelve framework crates organized by functional domain with strict five-layer unidirectional dependencies and zero lateral Layer 4 coupling.",
    sections: [
      {
        id: "layer-model",
        heading: "Unidirectional dependency layers",
        paragraphs: [
          "Every crate in crates/* belongs to one of five strict layers defined by ADR-013 and ADR-014. Lower layers depend solely on upper layers, and Layer 4 platform, backend, plugin and protocol crates maintain zero lateral dependencies.",
        ],
        table: {
          headers: ["Layer", "Crates", "Responsibilities", "Published"],
          rows: [
            [
              "Layer 1",
              "ironside-reactivity",
              "Zero-dependency Signal, ReadSignal, WriteSignal and Observer kernel",
              "Yes (1/1)",
            ],
            [
              "Layer 2",
              "ironside-core",
              "Pure types, geometry, style, unified Semantic Tree (8 families), Actor/Action/Revision/EditLease/Capability/Approval contracts, RenderScene, Renderer trait, a11y projection",
              "Yes (1/1)",
            ],
            [
              "Layer 3",
              "ironside-kernel, ironside-engine",
              "Sans-I/O headless Agent Kernel (ironside-kernel) + reactive UI runtime, Taffy layout, Hit Test, SceneBuilder and memory_renderer (ironside-engine)",
              "Yes (2/2)",
            ],
            [
              "Layer 4",
              "ironside-platform, render-gpu, render-terminal, widget, widget-macros, plugins, protocol",
              "Window & Native View Island, wgpu + cosmic-text, crossterm CellBuffer, standard controls & semantic_surface, declarative proc-macros, unified Capability plugin runtime, and JSON Schema 2020-12 / MCP / CLI protocol adapters",
              "6 of 7",
            ],
            [
              "Layer 5",
              "ironside-ui",
              "DesktopHost, mobile AppController, and TodoKernelApp multi-surface examples",
              "No (0/1)",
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
          "JSON-RPC 2.0 & MCP (2025-03-26): stdio server exposing Semantic Tree resources, schema-typed tools and revision subscriptions.",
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
          "Signal<T>: owns reactive value storage with ergonomic cloneable handles.",
          "ReadSignal<T> and WriteSignal<T>: split read and write capabilities across component boundaries.",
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
