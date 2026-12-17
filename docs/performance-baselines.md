# Ironside Performance Baselines

## 1,000-Row Virtualized Table 1 Hz Full Refresh (Issue 38)

Benchmark target: `crates/widget/benches/table_refresh_baseline.rs`

Command:

```bash
cargo bench -p ironside-widget --bench table_refresh_baseline --locked
```

Scenario:
- 1,000 logical task rows backed by per-row `Signal<u32>` (speed) and `Signal<u8>` (progress) inside
  `VirtualList` (viewport 420×560, row height 28 px, overscan 2).
- Every tick mutates all 1,000 rows' speed and progress signals, runs `Runtime::update()`,
  `LayoutTree::sync_widget_tree()`, `LayoutTree::compute()`, and `SceneBuilder::build_for_runtime()`.

Measured baseline (Apple Silicon macOS, `--release` / `bench` profile, 60 iterations after 5-tick warmup):

| Metric | Measured Baseline | Budget | Status |
| --- | --- | --- | --- |
| Average refresh latency (`avg`) | **349.3 µs / tick (0.35 ms)** | < 16.6 ms (60 fps) | Well within budget |
| Estimated single-core CPU at 1 Hz | **0.0349%** | < 5% | Well within budget |
| `RenderScene` draw calls per frame | **68** | O(visible rows) | Verified virtualized |
