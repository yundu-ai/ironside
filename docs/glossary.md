# Glossary - Ironside UI Framework

## Core Concepts

| Term | Definition |
|------|------------|
| **Component** | A composable UI unit defined by developers; specifies properties, state, and behavior. Not a renderable node itself. |
| **Widget** | A component instance in the Widget Tree; the Runtime's管理的语义节点. |
| **Widget Tree** | The structure managed by Runtime containing component instances and their relationships. |
| **Layout Tree** | Nodes used for layout calculation; derived from Widget Tree with constraints. |
| **Layout Engine** | Calculates geometry (position + size) based on constraints and layout rules. |
| **RenderScene** | A renderer-agnostic description of visual content: geometry, clipping, transforms, colors, gradients, images, text rendering commands. |
| **Renderer** | A backend that converts RenderScene or native nodes into output: GPU, Native, or Terminal. |
| **Platform Host** | Provides宿主环境能力: window, surface, event loop, input devices, DPI, system theming. |

## Architecture Layers

| Layer | Crates | Responsibilities |
|-------|--------|------------------|
| **Foundation** | `ironside-types`, `ironside-geometry` | Base types, IDs, geometry primitives |
| **Reactivity** | `ironside-reactivity` | Signal-based state management (independent) |
| **Component** | `ironside-component`, `ironside-widget` | Component definition and widget tree |
| **Layout** | `ironside-layout` | Layout calculation and geometry |
| **Styling** | `ironside-style`, `ironside-theme` | Rust-style types and design tokens |
| **Scene** | `ironside-scene` | Renderer-agnostic visual scene |
| **Runtime** | `ironside-runtime` | Component updates, lifecycle, events |
| **Render** | `ironside-render`, `ironside-render-gpu`, etc. | GPU, native, terminal backends |
| **Platform** | `ironside-platform` | Window, surface, input, OS integration |
| **Accessibility** | `ironside-a11y` | Accessibility semantic tree |
| **Text** | `ironside-text` | Typography, font fallback, measurement, IME |
| **Plugin** | `ironside-plugin-*` | Extension system |
| **UI** | `ironside-ui` | Application-facing composition facade |

## Rendering Backends

| Backend | Description | Default |
|---------|-------------|---------|
| **GPU Renderer** | WGPU-based custom drawing | Desktop/Mobile default |
| **Native Renderer** | Real OS controls (View Island) | Selective, by component |
| **Terminal Renderer** | Cell-based TUI output | Terminal/TUI default |

## Plugin System

| Term | Definition |
|------|------------|
| **Extension Point** | A named slot where plugins can contribute functionality |
| **Contribution** | A plugin's provided functionality (widget, command, theme, etc.) |
| **Capability** | A permission that plugins must request (UI, file, network, etc.) |
| **Host Services** | APIs provided by the host to plugins |
| **Extension Registry** | Central registry for tracking plugin contributions |

## Platforms

| Platform | Status | Renderer Support |
|----------|--------|------------------|
| Windows | Experimental | GPU, Native (Win32) |
| macOS | Experimental | GPU, Native (AppKit) |
| Linux | Experimental | GPU, Native (Wayland/X11) |
| Android | Experimental | GPU, Native (Android Views) |
| iOS | Experimental | GPU, Native (UIKit) |
| HarmonyOS | Experimental | GPU, ArkUI (minimal) |
| Terminal | Experimental | Terminal Cell |

## Key Principles

- **Rust First**: Core logic in Rust; platform glue minimal
- **No Web Runtime**: No HTML/CSS/DOM/WebView
- **Renderer Independent**: Component model decoupled from rendering
- **Platform Abstraction**: No platform types in public API
- **GPU First**: Custom drawing by default; native optional
- **Terminal First-class**: Independent backend, not a fallback
- **Modular**: Clear boundaries, independent crates
- **Plugin First-class**: Formal extension system
