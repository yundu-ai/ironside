# 03: Runtime 基础架构与树构建

**What to build:** Implement the core `Runtime` struct that owns the Widget Tree and provides the fundamental operations: mounting components, building their widget trees, and querying the current tree structure. After this ticket, the runtime can construct and inspect Widget Trees, but without signal reactivity or event handling yet.

**Blocked by:** 01: Component Trait + WidgetNode 基础模型, 02: ComponentContext 实现

**Status:** ready-for-agent

- [ ] `Runtime` struct implemented in `ferrum-runtime` as the single source of truth for the Widget Tree
- [ ] `Runtime::new()` creates an empty runtime; `Runtime::mount(component)` builds and stores the initial tree, returns a ComponentId
- [ ] `Runtime::tree()` or `tree_root()` provides read-only access to the current Widget Tree for inspection
- [ ] `Runtime::query(id)` finds a component by ID in the tree
- [ ] ComponentId properly tracks component identity across the tree (stable keys for future reconciliation)
- [ ] Runtime can handle nested components (components that return Instance nodes)
- [ ] All operations are single-threaded for now (no Mutex/Arc complexity)
- [ ] Unit tests for mounting simple and nested components, tree queries (> 80% coverage)
- [ ] Performance test: mounting a 100-node tree completes in < 1ms (baseline)
