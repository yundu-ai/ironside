# 04: Signal 依赖跟踪与反应式更新

**What to build:** Integrate `ferrum-reactivity` signals with the Runtime so that signal updates automatically trigger Widget Tree rebuilds. After this ticket, components can depend on signals, and when a signal changes, only the affected component subtrees are rebuilt—the core of Ferrum's reactive system.

**Blocked by:** 03: Runtime 基础架构与树构建

**Status:** ready-for-agent

- [ ] Runtime maintains a dependency graph: each component → signals it depends on
- [ ] When a component's `build()` reads a signal (via `cx.signal(id).read()`), the runtime records that dependency
- [ ] `Signal::set(value)` notifies the runtime of changes via a subscription mechanism (or the runtime subscribes to all signals)
- [ ] Runtime implements `on_signal_changed(signal_id)` to identify which components depend on that signal
- [ ] Only affected components are marked for rebuilding; unaffected branches are skipped
- [ ] `Runtime::rebuild(component_id)` rebuilds a single component and its dependents
- [ ] New tree replaces old tree (simple full-rebuild model for now; no diffing)
- [ ] Dependency graph is cleared and rebuilt on each full tree rebuild to avoid stale dependencies
- [ ] Integration tests with realistic components: counter (depends on one signal), form (depends on multiple signals) (> 80% coverage)
- [ ] Performance test: updating a signal in a 100-node tree triggers only affected subtree rebuild (< 1ms)
