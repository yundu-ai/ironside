# 01: Component Trait + WidgetNode 基础模型

**What to build:** Implement the foundational data types that enable all subsequent work: the `Component` trait for defining composable UI units, and the `WidgetNode` enum for representing the structure of the Widget Tree. After this ticket, developers can write simple components and compose them into basic UI structures, even though the runtime to execute them doesn't exist yet.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `Component` trait defined in `ferrum-component` with `build()` method and optional lifecycle hooks (`on_mount`, `on_unmount`)
- [ ] `WidgetNode` enum implemented with variants: `Text`, `Container`, `Column`, `Row`, `Instance`, `Fragment`, `Conditional`
- [ ] `ComponentContext` trait stub defined (will be fleshed out in ticket 2) so the `build()` signature is complete
- [ ] All types are `Send + Sync` and properly exported from `ferrum-component`
- [ ] Example component implementations provided in module-level documentation (at least one leaf component and one container)
- [ ] All types compile without warnings
- [ ] Basic unit tests for `WidgetNode` construction and pattern matching (> 80% coverage)
