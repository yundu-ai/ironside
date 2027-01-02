---
name: ironside
description: Use when building or contributing to Ironside, the Rust-first cross-platform application and hybrid rendering framework for both humans and AI Agents. Covers the 22-crate five-layer unidirectional architecture, seven native production targets (desktop, mobile, HarmonyOS, and embedded MCU), the 8 standard semantic families, Agent Kernel modeling, and pre-commit quality gates. Trigger when adding crates, widgets, embedded renderers, or KernelApps, refactoring module boundaries, checking architecture red lines, or preparing CI verification.
license: Apache-2.0
compatibility: Rust 1.85+ (Edition 2024), Cargo workspace; supports seven native production targets (Windows/macOS/Linux/Android/iOS/HarmonyOS/Embedded MCU), Terminal Renderer, Headless CLI/MCP, and WebAssembly (`wasm32-wasip2` / `#![no_std]` `render-embedded`).
metadata:
  author: yundu-ai
  version: "0.8.1"
  spec: "https://agentskills.io/specification"
---

**English** | [简体中文](SKILL.zh-CN.md)

# Ironside Framework & Architecture Guide

Ironside is a Rust-first, zero-Web-runtime cross-platform application and hybrid rendering framework designed for both humans and AI Agents. Its official core and renderers do not depend on HTML, CSS, DOM, or WebView; a headless deterministic **Agent Kernel** and **Semantic Tree** drive all attached **Renderer** backends (GPU, Software, Native, Terminal, Embedded) and external protocol adapters.

## Core Design Principles

1. **Semantic-First**: Define application state, JSON Schema Draft 2020-12 typed `Action` handlers, and `Semantic Tree` projection inside a UI-free `KernelApp`. Both human surface interactions and AI Agent calls converge on `Action`.
2. **Five-Layer Unidirectional Dependencies**: All 22 workspace crates follow strict top-down layering (Layer 5 -> Layer 1). Cycles are forbidden, and Layer 4 crates have zero lateral dependencies (except `ironside-widget` -> `ironside-widget-macros` per ADR-0015).
3. **Strict 500-Line & Cohesive Directory Rules**: Any handwritten production source file under `crates/**/src/**/*.rs` must remain `<= 500` lines. Split larger modules into domain subdirectories (`<module>/mod.rs` + role-named submodules) with zero `A/A.rs` module inception, zero repeated parent-directory prefixes/suffixes, and subdirectory unit tests inside `<module>/tests.rs`—never use `#[path = "..."]`.
4. **Clean Publish Boundaries**: Publishable crates must never depend on the Layer 5 facade `ironside-ui`. Layer 1 crates (`ironside-reactivity` default, `ironside-debug`) remain zero-dependency; `ironside-render-embedded` compiles `#![no_std]` with zero default external deps.
5. **Domain Terminology**: Follow `GLOSSARY.md` consistently (`Agent Kernel`, `Semantic Tree`, `SemanticKey`, `Action`, `Revision`, `EditLease`, `Capability`, `Approval`, `KernelApp`, `Action Log`, `Embedded Renderer`, `Display Target`, `Hardware Preview Bridge`, `Debug Mode`, `Inspector`).

## Development Workflow

1. **Locate the Layer**: Identify which crate (Layers 1–5) owns the change and verify dependency direction and Layer 4 isolation (see `references/architecture-and-layers.md`).
2. **Model Semantics First & Prefer `rsx!`**: For new state or interactions, design `SemanticKey`, semantic family/role, typed `Action` schemas, and `Capability` rules in `KernelApp` before mapping to `ironside-widget` or concrete renderers (see `references/semantic-families.md`). When authoring declarative UI views, **prefer the `rsx!` proc-macro from `ironside-widget-macros`** (re-exported via `ironside::prelude::*` and `ironside_widget::rsx!`), which compiles at build time with zero runtime overhead directly to native `WidgetNode`/`StyledNode`/`Component` trees.
3. **Keep Modules Cohesive**: Keep every production `.rs` file `<= 500` lines and place unit tests in sibling `tests.rs` or `<file>_tests.rs`.
4. **Run Full Quality Gates**: Before committing, run `cargo gate:crates` (or `cargo gate:web` / `cargo gate:all`), covering `fmt`, `xtask audit`, host + Linux/Windows cross-target `clippy`, `wasm32` checks, workspace tests, and example builds (see `references/quality-gates.md`).

## Related Skills

- Authoring declarative UI views, components, layouts, and controls with **`rsx!`** (preferred default): see `ironside-rsx`.
- Using the unified `is` CLI for diagnostics, schema validation, hardware preview, live attach, or running the developer MCP server: see `ironside-cli`.
- Zero-reflash ESP32/MCU hardware live preview, `#![no_std]` `ironside-render-embedded`, and standalone embedded firmware workflows: see `ironside-hardware`.
- Integrating or debugging MCP `2026-07-28`, JSON Schema Draft 2020-12, `BinaryV1` preview framing, `.ironside-trace`, or read-only time-travel replay: see `ironside-protocol`.

## Progressive Disclosure References

Load only the reference needed for the task at hand:

- [Five-Layer 22-Crate Architecture & Red Lines](references/architecture-and-layers.md): Layer responsibilities, 500-line rule, Layer 4 isolation, and publish boundaries.
- [8 Standard Semantic Families & Agent Kernel Primitives](references/semantic-families.md): `SemanticFamily` / `SemanticRole`, `SemanticKey`, `KernelApp`, and governance primitives.
- [Full CI Quality Gate Commands](references/quality-gates.md): `fmt`, host & cross-target `clippy`, `wasm32`, tests, examples, and release dry-run commands.
