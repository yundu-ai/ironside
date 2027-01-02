//! Systematic regression property tests & invariant differential oracles covering historical
//! Ironside bugs and core subsystem invariants:
//!
//! 1. `dirty_diff` flat fast-path vs full stack-aware oracle equivalence
//! 2. `overflow-x` / `overflow-y` independent clipping & balanced `PushClip`/`PopClip` stack
//! 3. `TextEditorModel` preedit-cancel zero residue, mid-selection replacement & UTF-8 invariants
//! 4. `ironside-reactivity` diamond DAG glitch-free batching & generational `Copy` handle ABA safety
//! 5. `VariableHeightIndex` Fenwick tree prefix sums vs naive O(N) oracle
//! 6. `AgentKernel` Default-Deny non-bypassability & strict revision monotonicity

mod engine;
mod kernel_a11y;
mod text_reactivity;
