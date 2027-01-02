use super::variable_virtual::{
    ScrollAnchor, VariableHeightIndex, VirtualGridMetrics, VirtualKeyedStatePool,
    VirtualScrollAction, WindowedSemanticsSnapshot,
};

#[test]
fn variable_height_index_scales_to_100k_rows_with_constant_visible_window() {
    let mut index = VariableHeightIndex::new(100_000, 48.0);
    index.set_measured_height(0, 96.0);
    index.set_measured_height(50_000, 140.0);

    assert!((index.offset_of(1) - 96.0).abs() < 1e-2);
    let mid_y = index.offset_of(50_000);
    let range = index.visible_range(mid_y, 800.0, 2);
    assert!(range.contains(&50_000));
    assert!(
        range.len() <= 25,
        "visible window should remain O(visible), got {}",
        range.len()
    );

    let sem = WindowedSemanticsSnapshot::from_range(index.len(), range);
    assert_eq!(sem.total_count, 100_000);
    assert!(sem.has_prev_sentinel);
    assert!(sem.has_next_sentinel);
}

#[test]
fn scroll_anchor_preserves_visual_position_when_prepending_rows() {
    let old_keys: Vec<String> = (0..1000).map(|i| format!("row-{i}")).collect();
    let old_index = VariableHeightIndex::new(old_keys.len(), 60.0);
    let old_scroll_y = 6025.0; // row-100 top is 6000.0, relative top is -25.0
    let anchor = ScrollAnchor::capture("row-100", old_index.offset_of(100), old_scroll_y);

    // Prepend 500 new rows with variable measured heights.
    let mut new_keys: Vec<String> = (0..500).map(|i| format!("new-{i}")).collect();
    new_keys.extend(old_keys);
    let mut new_index = VariableHeightIndex::new(new_keys.len(), 60.0);
    new_index.set_measured_height(0, 120.0);
    new_index.set_measured_height(1, 90.0);

    let reconciled_y = anchor.reconcile_scroll_y(
        |key| new_keys.iter().position(|k| k == key),
        &new_index,
        800.0,
        old_scroll_y,
    );
    let new_anchor_top = new_index.offset_of(600);
    assert!(((new_anchor_top - reconciled_y) - anchor.relative_top_px).abs() < 1e-2);
}

#[test]
fn semantic_scroll_actions_and_grid_metrics_and_keyed_state_pool() {
    let index = VariableHeightIndex::new(1000, 50.0);
    let jumped = index.apply_scroll_action(VirtualScrollAction::ScrollToIndex(200), 0.0, 500.0);
    assert!((jumped - 10_000.0).abs() < 1e-2);
    let nudged = index.apply_scroll_action(VirtualScrollAction::ScrollBy(125.0), jumped, 500.0);
    assert!((nudged - 10_125.0).abs() < 1e-2);

    let grid = VirtualGridMetrics::new(10_000, 4, 120.0, 12.0);
    let items = grid.visible_item_range(1320.0, 600.0, 1);
    assert!(items.len() <= 40);

    let mut pool = VirtualKeyedStatePool::new(2);
    *pool.get_or_insert_with("k1", || 10) = 11;
    *pool.get_or_insert_with("k2", || 20) = 22;
    assert_eq!(*pool.get_or_insert_with("k1", || 0), 11);
    // Inserting k3 evicts LRU k2, preserving k1.
    *pool.get_or_insert_with("k3", || 30) = 33;
    assert_eq!(pool.len(), 2);
    assert_eq!(*pool.get_or_insert_with("k1", || 0), 11);
}
