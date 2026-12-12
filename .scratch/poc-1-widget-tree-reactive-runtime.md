---
labels:
  - ready-for-agent
  - poc
  - priority:p0
status: open
created: 2026-09-22
---

# Specification: POC-1 Widget Tree + Reactive Runtime

## Problem Statement

The Ferrum UI Framework's core architecture separates Component/Widget Tree from the reactive system. Before investing in layout engines, renderers, and platform integrations, we must validate that:
1. Components can be defined with a clear, composable trait interface
2. The Widget Tree structure can faithfully represent UI hierarchies
3. Signal-based reactivity properly triggers Widget Tree updates
4. Events flow correctly through the Widget Tree to components

Without this foundational validation, subsequent POCs (layout, rendering, platform integration) will be built on potentially unstable ground.

## Solution

Implement a minimal but complete Widget Tree runtime that:
- Defines the `Component` trait for composable UI units
- Creates the `WidgetNode` structure for Widget Tree nodes
- Integrates `ferrum-reactivity` signals to drive Widget Tree updates
- Implements event dispatch through the Widget Tree
- Provides test harnesses for validation

This POC is **not** about rendering, layout, or platform integration. It focuses purely on the data model and state management layer.

## User Stories

1. As a Ferrum framework contributor, I want to define a custom component with props and state, so that I can compose UI hierarchies
2. As a Ferrum framework contributor, I want to nest components in a tree structure, so that I can build complex UIs from simple parts
3. As a framework user, I want signal updates to automatically rebuild affected Widget Tree branches, so that the UI stays in sync with application state
4. As a framework user, I want events (clicks, keyboard, focus) to propagate through the Widget Tree to the target component, so that components can respond to user interaction
5. As a framework user, I want to subscribe to Widget Tree updates, so that renderers can be notified of changes
6. As a Ferrum contributor, I want clear error messages when components misuse the Widget Tree API, so that debugging is straightforward
7. As a framework user, I want components to have clear lifecycle hooks (create, mount, update, unmount), so that I can initialize and cleanup resources
8. As a Ferrum contributor, I want the Widget Tree to track component identity across updates, so that DOM-like reconciliation is possible in future POCs
9. As a framework user, I want to pass callbacks between components, so that child components can notify parents of events
10. As a framework user, I want multiple independent Widget Trees to coexist in memory, so that I can test components in isolation or run multiple UI instances
11. As a performance-conscious contributor, I want to benchmark Widget Tree creation and update time, so that we can set performance baselines
12. As a framework user, I want to query the Widget Tree structure for testing and debugging, so that I can introspect the current UI state
13. As a Ferrum contributor, I want all Component implementations to satisfy a common interface, so that the runtime can treat all components uniformly
14. As a framework user, I want components to declare data dependencies on signals, so that the runtime can optimize which branches need rebuilding

## Implementation Decisions

### 1. Component Trait Definition

The `Component` trait will be the primary abstraction for UI units:

```rust
pub trait Component: Send + Sync {
    // Returns the widget tree for this component given the current context
    fn build(&self, cx: &mut ComponentContext) -> WidgetNode;
    
    // Lifecycle hooks (optional)
    fn on_mount(&self) {}
    fn on_unmount(&self) {}
}
```

**Rationale**: A function-like interface (build) is simpler than a full render-function pattern, aligns with Rust's functional paradigm, and matches how modern reactive frameworks (SolidJS, Svelte) work.

### 2. WidgetNode Enumeration

Widget Tree nodes will be represented as an enum supporting:
- Leaf nodes: `Text`, `Image`
- Container nodes: `Container`, `Column`, `Row`
- Component instantiation: `Instance(ComponentId, props, children)`
- Special nodes: `Fragment`, `Conditional`

**Rationale**: An enum provides exhaustiveness checking at compile time, makes pattern matching natural, and keeps the runtime focused on a closed set of node types.

### 3. ComponentContext Mutable Borrowing

Each component's `build()` method receives a `ComponentContext` that provides:
- Access to the current Signal state via `cx.signal(id).read()`
- Event subscription: `cx.on_event(handler)`
- Child widget collection: `cx.children()`
- Component identity: `cx.id()`

**Rationale**: A context object centralizes all runtime interactions, making it easy to add new capabilities later. Mutable borrowing ensures components declare all their dependencies upfront.

### 4. Signal Dependency Tracking

When a component reads from a signal during `build()`, the runtime records that dependency. When the signal updates, the runtime marks only affected components for rebuilding.

**Rationale**: Fine-grained reactivity avoids unnecessary updates, keeps performance predictable, and aligns with modern reactive systems (Solid, Vue 3).

### 5. Widget Tree Reconciliation (Future)

Nodes will carry a stable `key` or `id` across updates. When comparing old and new trees, nodes with matching keys are considered the same widget, preserving internal state (e.g., text input cursor position).

**Rationale**: This prepares for efficient updates and prevents DOM thrashing. The reconciliation logic itself will be POC-2+ work, but the groundwork is laid here.

### 6. Event Dispatch Model

Events originate from the renderer and are dispatched via the Widget Tree:

```
Event (PointerEvent, KeyboardEvent, etc.)
  → Runtime.dispatch_event(target_id, event)
  → Runtime walks up tree calling component.on_event()
  → Components update signals or emit callbacks
  → Changed signals trigger dependent component rebuilds
```

**Rationale**: Bottom-up event propagation is familiar to web developers and plays well with signal-based updates. Components remain passive until events arrive, keeping the model simple.

### 7. Runtime Owns Widget Tree

The `Runtime` struct is the single source of truth for the current Widget Tree. Components don't hold references to tree nodes; they describe their subtree via `build()`.

**Rationale**: Centralized ownership prevents aliasing bugs, makes garbage collection straightforward, and simplifies reasoning about tree updates.

### 8. No Rendering in This POC

The Widget Tree is purely a data model. Rendering (and all Renderer trait interactions) are out of scope. The POC validates that the tree **can be built and updated correctly**, not that it **can be drawn**.

**Rationale**: This keeps the POC scope manageable, avoids platform dependencies, and isolates the reactive/data layer from graphics concerns.

## Testing Decisions

### What Makes a Good Test

A test should:
- Verify **external behavior** of the Widget Tree (e.g., "component built correctly", "signal update triggered rebuild")
- **Not** inspect internal state (e.g., "dependency list has 3 items") unless that internal state is essential to correctness
- Use **realistic scenarios** (actual component definitions) rather than mocks
- Be **deterministic** and isolated from other tests
- Run **quickly** (< 100ms per test)

### Modules to Test

1. **`ferrum-component`** (`WidgetNode`, `Component` trait, `ComponentContext`)
   - Building simple components
   - Nesting components
   - Component identity preservation
   - Error cases (invalid component structure)

2. **`ferrum-runtime`** (`Runtime`, event dispatch, signal integration)
   - Creating and updating Widget Trees
   - Signal changes triggering dependent rebuilds
   - Event dispatch to components
   - Lifecycle hooks (mount/unmount)
   - Reconciliation with keys

3. **Integration between `ferrum-component` and `ferrum-reactivity`**
   - Signal reads during `build()` register dependencies
   - Signal updates trigger correct subtree rebuilds
   - Multiple independent Widget Trees don't interfere

### Prior Art / Test Patterns

- **React Testing Library** pattern: test user interactions (events), not implementation
- **Elm Fuzz Testing**: generate random component trees and verify stability
- **Taffy Layout Tests**: benchmark performance thresholds and detect regressions
- **Property-Based Testing**: generate random Widget Trees and verify invariants (e.g., all nodes have valid IDs)

### Test Examples

```rust
// Test 1: Simple component build
#[test]
fn component_builds_widget_tree() {
    let component = MyTextComponent { text: "Hello" };
    let node = component.build(&mut ComponentContext::new());
    assert!(matches!(node, WidgetNode::Text { .. }));
}

// Test 2: Signal update triggers rebuild
#[test]
fn signal_change_triggers_rebuild() {
    let signal = Signal::new(0);
    let component = CounterComponent { signal };
    
    let mut rt = Runtime::new();
    rt.mount(component);
    
    let initial_tree = rt.tree().clone();
    signal.set(1); // Update
    
    let updated_tree = rt.tree();
    assert_ne!(initial_tree, updated_tree);
}

// Test 3: Event dispatch
#[test]
fn event_dispatches_to_component() {
    let signal = Signal::new(false);
    let component = ToggleComponent { signal };
    
    let mut rt = Runtime::new();
    let target_id = rt.mount(component);
    
    rt.dispatch_event(target_id, Event::PointerClick);
    
    assert_eq!(signal.read(), true); // Component updated signal
}

// Test 4: Component lifecycle
#[test]
fn component_lifecycle_hooks_called() {
    let mounted = Signal::new(false);
    let component = LifecycleComponent { mounted };
    
    let mut rt = Runtime::new();
    let id = rt.mount(component);
    assert_eq!(mounted.read(), true); // on_mount called
    
    rt.unmount(id);
    assert_eq!(mounted.read(), false); // on_unmount called
}
```

### Coverage Goals

- **Statement coverage**: > 80% of non-trivial code paths
- **Branch coverage**: > 75% (all if/else, all match arms)
- **Scenario coverage**: common use cases (single component, nested components, signals, events, lifecycle)

## Out of Scope

- **Layout Calculation**: This POC does not calculate geometry or sizes. The Layout Tree is out of scope.
- **Rendering**: No GPU, Native, or Terminal rendering. No `Renderer` trait implementation.
- **Platform Integration**: No window creation, event loop, or input devices. Events are injected by tests.
- **Persistence**: The Widget Tree is ephemeral; there's no serialization or state save/restore.
- **Performance Optimization**: While we benchmark, micro-optimizations (e.g., memory pooling) are not priorities yet.
- **Accessibility**: The accessibility tree (`ferrum-a11y`) is out of scope; focus is on the core Widget Tree.
- **Styling**: Visual properties (color, font, etc.) are out of scope; the focus is on structure.
- **Text Rendering**: Text metrics and glyph layout (`ferrum-text`) are deferred to later POCs.
- **Plugins**: The plugin system will integrate with this POC later; for now, components are static.
- **Hot Reloading**: Code reloading and development tools are deferred.
- **Multi-threaded Widget Trees**: For now, assume single-threaded runtime; concurrency is a future concern.

## Further Notes

### Rationale for POC-1 as Foundation

The Widget Tree and Reactive Runtime are the **data layer** of Ferrum. If they're unstable, all higher layers (layout, rendering, platform) will be built on a shaky foundation. By validating this layer early and independently, we:

1. Build confidence in the core architecture
2. Establish a testing baseline for performance and correctness
3. Create reusable test infrastructure for later POCs
4. Decouple reactive/data work from graphics/platform work (team parallelization)

### Expected Challenges

- **Lifetime Complexity**: Managing component lifetimes, especially with nested components and signals, can be subtle. The `ComponentContext` design should help, but may need iteration.
- **Dependency Tracking**: Automatically detecting which signals a component depends on (without explicit registration) is non-trivial. If the signal API doesn't support this, we may need explicit dependency lists.
- **Reconciliation**: Key-based reconciliation requires careful handling of moved/removed/added nodes. We'll prototype this but keep the core POC focused on correctness, not optimization.

### Success Criteria

- [ ] All 14 user stories have passing test cases
- [ ] `ferrum-component` and `ferrum-runtime` have > 80% test coverage
- [ ] Widget Tree creation + update benchmark: < 1ms for 100-node tree (establish baseline)
- [ ] Code review approved by at least one maintainer
- [ ] Documentation (README, examples) explains the Widget Tree model for new contributors
- [ ] No unresolved `TODO` comments in code

### Next Steps (Post-POC-1)

1. **POC-2**: Validate Layout Engine with Taffy; integrate layout calculation into the Runtime
2. **POC-3**: Implement a simple GPU Renderer; integrate RenderScene generation from Widget Tree
3. **POC-4+**: Platform integration, mobile, terminal rendering, and plugins build on this foundation

