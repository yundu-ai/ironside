# 05: POC-2 布局性能基线与 ADR-008 验收收尾

**What to build:** 新增零外部基准依赖的布局性能基准，实测 1,000 节点布局计算、单节点变更增量布局与单次坐标命中测试耗时（对照 ADR-008 POC-2 性能指标），产出 POC-2 验收报告逐项给出结论并记录任何 ADR 冲突，更新全部工单与规格状态为 `done`。

**Blocked by:** 04

**Status:** done

- [x] 在 `ironside-layout` 下新增零外部基准框架依赖的性能基准（`harness = false`），覆盖：1,000 节点全量布局计算、单节点文本/样式变更后的增量同步与布局重算、以及 1,000 节点树上的单次坐标 `hit_test`
- [x] 基准采用 setup/teardown 隔离与合理分批采样，在 release 模式下强校验节点数与计算结果，不作为 CI 硬门槛
- [x] 运行布局基准并记录实测 Median / P95 / P99 / Mean（参考量级：1,000 节点布局 < 1ms，对照 ADR-008 的 P99 < 5ms 通过标准）
- [x] 产出 POC-2 验收报告，逐项对照 ADR-008 POC-2 验证项给出结论，并显式记录与 ADR-008 的差异（如有）而不悄悄改写原 ADR
- [x] 全量门禁通过：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`
- [x] 更新 POC-2 的 `spec.md` 与 `01..05` 全部工单状态为 `done`

## Comments

- 基准实测（Darwin arm64, rustc 1.100.1, `cargo bench -p ironside-layout --bench layout_baseline --locked`）：1,000 节点全量布局（单次采样 `500×1`）median `666.333 us` / P99 `1,097.167 us`（`< 5 ms` 通过标准）；单节点增量同步与重算（批均值 `100×20`）median `87.223 us` / P99 `109.058 us`；1,000 节点单次 `hit_test`（批均值 `100×500`）median `17.300 us` / P99 `18.590 us`。
- 完整验收报告、ADR-008（含示意 API 与 `>80%` 覆盖率工具未安装说明）/ ADR-0009 落地收口与下阶段版本提示均已写入 `.scratch/poc-2-layout-engine/report.md`。
