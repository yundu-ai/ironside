# 05: 事件分发与生命周期

**What to build:** Implement event dispatch through the Widget Tree and component lifecycle hooks. After this ticket, the runtime can deliver user events (clicks, keyboard, etc.) to target components, and components can initialize/cleanup via lifecycle hooks.

**Blocked by:** 03: Runtime 基础架构与树构建, 04: Signal 依赖跟踪与反应式更新

**Status:** ready-for-agent

- [ ] `Runtime::dispatch_event(target_id, event)` routes an event to the target component and up the tree (bubble pattern)
- [ ] Event types defined in `ferrum-runtime`: `PointerEvent`, `KeyboardEvent`, `FocusEvent`, `WindowEvent` (from ADR-004)
- [ ] Components can register event listeners via `cx.on_event(handler_fn)` during `build()` and are called when events arrive
- [ ] Component lifecycle hooks invoked: `on_mount()` when component enters tree, `on_unmount()` when removed
- [ ] Lifecycle hooks allow components to initialize state, subscribe to external sources, and cleanup resources
- [ ] Event dispatch is synchronous (no async event handling in this POC)
- [ ] Multiple listeners on the same component all receive the event
- [ ] Event handler can mutate signals, triggering rebuilds (integration with ticket 4)
- [ ] Integration tests: button click updates signal, form submit event, keyboard input focus handling (> 80% coverage)
- [ ] Component lifecycle tests: mount hooks called on tree entry, unmount hooks on tree exit
