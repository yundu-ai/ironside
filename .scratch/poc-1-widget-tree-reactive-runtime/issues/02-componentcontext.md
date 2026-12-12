# 02: ComponentContext 实现

**What to build:** Implement the `ComponentContext` struct that components receive during `build()`. This context is the bridge between components and the runtime, providing access to component identity, signal state, event subscriptions, and child widgets. After this ticket, components can query their context and declare dependencies, preparing the groundwork for signal tracking.

**Blocked by:** 01: Component Trait + WidgetNode 基础模型

**Status:** ready-for-agent

- [ ] `ComponentContext` struct implemented in `ferrum-component` with methods: `id()`, `children()`, `on_event(handler)`, `signal(id).read()`
- [ ] ComponentContext is passed as `&mut` to `Component::build()` to enforce sequential, single-threaded access
- [ ] Proper error handling for invalid context operations (e.g., accessing non-existent signal)
- [ ] Context provides a way to register event listeners (signature prepared, actual dispatch in ticket 5)
- [ ] All context methods compile and have proper documentation
- [ ] Unit tests for ComponentContext API (> 80% coverage)
- [ ] Example code in docs shows how components use context to build nested structures
