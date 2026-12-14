# Glossary - Ironside UI Framework

> Note: The canonical domain glossary lives in [GLOSSARY.md](../GLOSSARY.md) at the repository root. This document serves as an English quick reference for architecture layers and high-level terms.

## Core Concepts

| Term | Definition |
|------|------------|
| **Component** | A composable UI unit defined by developers; specifies properties, state, and behavior. Not a renderable node itself. |
| **Widget** | A component instance in the Widget Tree; the semantic node managed by the Runtime. |
| **Widget Tree** | The structure managed by Runtime containing component instances and their relationships. |
| **Layout Tree** | Nodes used for layout calculation; derived from Widget Tree with constraints. |
| **Layout Engine** | Calculates geometry (position + size) based on constraints and layout rules. |
| **RenderScene** | A renderer-agnostic description of visual content: geometry, clipping, transforms, colors, gradients, images, text rendering commands. |
| **SceneBuilder** | Translates a Widget Tree and Computed Geometry into a unified RenderScene consumed by GPU, Memory, and Terminal renderers. |
| **Renderer** | A backend that converts RenderScene or native nodes into output: GPU, Native, Memory, or Terminal. |
| **Platform Host** | Provides host OS capabilities: window, surface, event loop, input devices, DPI, Native View Island, and mobile AppController integration. |

## Architecture Layers

| Layer | Crate | Responsibilities |
|-------|-------|------------------|
| **1. Reactivity** | `ironside-reactivity` (`crates/reactivity`) | Zero-dependency signal-based state management (independent) |
| **2. Core** | `ironside-core` (`crates/core`) | Pure types, geometry, style, component, widget, scene, render trait, text, a11y |
| **3. Engine** | `ironside-engine` (`crates/engine`) | Reactive runtime, Taffy layout, Hit Test, SceneBuilder, and memory renderer |
| **4. Platform & Backends** | `ironside-platform`, `ironside-render-gpu`, `ironside-render-terminal`, `ironside-plugins` | Host OS / Native View Island, GPU backend, Terminal backend, and plugin system (zero lateral dependencies) |
| **5. UI & Tools** | `ironside-ui` (`crates/ui`), `ironside-xtask` (`crates/xtask`) | Application-facing facade, examples, mobile `AppController`, and workspace release CLI |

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
