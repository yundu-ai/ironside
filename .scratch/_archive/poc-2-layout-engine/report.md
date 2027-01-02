# POC-2 验收报告与布局性能基线

**日期：** 2026-12-14  
**范围：** `.scratch/poc-2-layout-engine/spec.md`（Ticket 01–05 全部完成）  
**基准命令：** `cargo bench -p ironside-layout --bench layout_baseline --locked`  
**运行环境：** macOS (`Darwin arm64`)，`rustc 1.100.1 (20ddd0171 2026-11-25)`，`bench` profile（optimized，测量时系统负载约 `8.48`）

---

## 一、性能基线（不作为 CI 硬门槛）

`full_layout_1000_nodes` 将 `LayoutTree::new()`、`sync_widget_tree()` 与析构隔离在计时区间之外，单次独立采样 500 轮（`500 × 1`）测量 1,000 个精确嵌套节点（1 根 Column + 50 Row 分组 + 949 叶子节点）的 `LayoutTree::compute()`，并在 release 模式下校验根节点与中部深层子叶节点的非零几何坐标。`incremental_single_update_1000_nodes` 与 `hit_test_1000_nodes` 采用分批采样消除亚毫秒时钟量化误差（其 P95/P99 为批均值分位；`assert_eq!` 均位于计时循环之外）。

| 基准项 | 场景描述 | 采样规格 | Median | P95 | P99 | Mean | Min | 参考量级 / ADR-008 |
| ------ | -------- | -------- | -----: | --: | --: | ---: | --: | ------------------ |
| `full_layout_1000_nodes` | 1,000 节点嵌套 Flex 树全量 `compute()`（单次采样） | 500 × 1 | 666.333 µs | 826.875 µs | **1,097.167 µs** | 674.498 µs | 548.500 µs | ~1,000 µs（ADR-008 通过标准 P99 < 5,000 µs） |
| `incremental_single_update_1000_nodes` | 1,000 节点树内单 `Signal` 写文本 + `Runtime::update()` + `sync_changes()` + `compute()`（批均值） | 100 × 20 | 87.223 µs | 102.777 µs | 109.058 µs | 86.595 µs | 62.846 µs | < 1,000 µs |
| `hit_test_1000_nodes` | 1,000 节点树单次坐标 `hit_test()` 命中中部深层叶子（批均值） | 100 × 500 | 17.300 µs | 18.253 µs | 18.590 µs | 17.150 µs | 15.328 µs | < 100 µs |

> 结论：1,000 节点全量布局在高负载宿主机上 **Median = 0.666 ms、P99 = 1.097 ms**（空载下实测 P99 约 `0.72 ms`），显著优于 ADR-008 的 `P99 < 5 ms` 通过标准；配合 `TextMeasurer::metrics_fingerprint()` 保留 Taffy 子树缓存，单节点变更增量同步与重算中位数仅 **87.2 µs**（较全量快约 7.6 倍）。注：本基准以定宽叶子 + 1 个响应式文本叶为主，未来 POC-3 / POC-6 接入真实字体引擎与终端宽度后可补充大面积折行文本与 Stack 场景对照。

---

## 二、ADR-008 POC-2 验证项逐项结论

对照 `docs/adr/008-poc-validation-plan.md` 中 POC-2 的验证项与 `spec.md` 目标：

| 验证项 | 结论 | 验证依据 |
| ------ | ---- | -------- |
| **基础值类型统一与带样式 `WidgetTree`** | ✅ 通过 | `Insets`/`Transform` 唯一归属 `ironside-geometry`，`Color` 与全部布局/视觉 `Style` 唯一归属 `ironside-style`（删除 `ironside-scene` 与 `ironside-layout` 中重复定义）；`WidgetNode::with_style` 与 `Widget::style()` 零破坏兼容 POC-1，`WidgetKind::Component` 包装节点保持透明并将外层样式向下合并至内部具体节点。`styled_widget_tree` 4 项集成测试 + 基础单测全通过。 |
| **Taffy 能处理 Flex / Stack 与盒子约束** | ✅ 通过 | 将 `BoxConstraints` 修正为 `ComputedGeometry`（全局逻辑坐标 `f32`，关闭 Taffy 像素取整），完整支持 Flex（`Row`/`Column`、对齐、`gap`、`flex_grow`/`flex_shrink`、`padding`/`margin`、`min`/`max`、`Overflow::{Visible, Clip}`）、Stack（1×1 Grid 叠放与 9 方位对齐）以及可注入的 `TextMeasurer`（单行、显式换行、按 `known_dimensions`/显式宽/`max_width` 自动折行、切换测量器自动失效缓存）。`layout_engine` 17 项集成测试 + 6 项单元测试全通过。 |
| **`WidgetTree` 同步与坐标 `Hit Test` 闭环** | ✅ 通过 | `LayoutTree::sync_widget_tree` 与 `sync_changes(&WidgetChanges)` 实现全量与无泄漏增量同步，透明传导 `WidgetKind::Component` 且跳过 `WidgetKind::Empty` 避免幽灵 `gap`；`hit_test` 按视觉逆序命中支持 `Stack` 顶层优先与 `Overflow::Clip` 子树剪枝，端到端贯通「坐标命中 → `Runtime::dispatch_event` 冒泡 → 写 `Signal` → `update()` → 增量重算」。`widget_tree_sync_and_hit_test` 9 项集成测试全通过。 |
| **共享 `SceneBuilder → RenderScene` 枢纽** | ✅ 通过 | `RenderScene` / `DrawCall` 扩展支持带圆角/边框矩形与有序 `PushClip`/`PopClip` 裁剪栈；`SceneBuilder::build` 前序生成最小必要绘制指令（纯结构容器、空节点及全透明/零宽边框不产出冗余指令，带 `padding` 文本自动偏移绘制起点），同步适配 `MemoryRenderer`。`scene_builder` 9 项集成测试 + `MemoryRenderer` 4 项单元测试全通过。 |
| **1,000 节点布局性能（P99 < 5ms）** | ✅ 通过 | 实测 1,000 节点全量布局 P99 = `1.097 ms`（`< 5 ms`），单节点增量更新 P99 = `0.109 ms`。 |

---

## 三、与既有 ADR 的差异与工程说明（未静默改写原 ADR）

1. **与 `ADR-008` POC-2 示意 API 及全局覆盖率标准的差异**
   - **示意 API 差异**：`ADR-008` POC-2 示例写作 `add_node()`、`set_flex_direction(...)`、`add_child(...)` 与 `BoxConstraints::tight(...)` / `measure(root, constraints)`；POC-2 按 `spec.md` 与 `GLOSSARY.md` 实现为 `LayoutTree::upsert_leaf / upsert_container`、`sync_widget_tree / sync_changes` 与 `compute(constraints_or_viewport, &measurer)`，并将布局输出由原占位名 `BoxConstraints` 修正为 `ComputedGeometry`。
   - **覆盖率量化门槛**：`ADR-008` 全局通过标准写了「单元测试覆盖率 > 80%」。本机与仓库尚未安装/配置覆盖率采集工具（未检测到 `cargo-llvm-cov`、`cargo-tarpaulin`、`llvm-cov`）；POC-2 通过 41 项 `ironside-layout` 测试（6 单元 + 35 集成）及全仓 **134 项测试**与全部 5 个工单的双轴 `/code-review` 把关质量，行覆盖率百分比尚未通过工具实测，待接入 CI 覆盖率工具时补齐。
2. **对 `ADR-0009` 依赖 DAG 的落地收口**
   - 为严格守住 `ADR-0009` 中「`ironside-scene` 作为纯数据层、下游 `Renderer` 不传递依赖 `taffy`」以及「`ironside-layout` 与 `ironside-runtime` 并列分层」的约束：
     - 将纯数据 `WidgetChanges` 下沉至 `ironside-widget`（`ironside-runtime` 与 `ironside-ui` 原样重导出），使 `ironside-layout` 零依赖 `ironside-runtime`；
     - 将 `SceneBuilder` 放在 `ironside-layout` 中（`ironside-ui` 原样重导出），使 `ironside-scene` 仅依赖 `ironside-geometry` 与 `ironside-style`。
3. **发布版本提示（CI `publish --dry-run`）**
   - 因 `ironside-component@0.2.0`、`ironside-widget@0.2.0` 与 `ironside-runtime@0.2.0` 已发布至 crates.io，当前分支新增了 `WidgetNode` / `Widget` 的样式 API 与依赖边（`ironside-geometry`、`ironside-style` 已解除 `publish = false`）；推送触发包含 `cargo publish --workspace --dry-run --locked` 的 CI 前，需确认并将 workspace 版本号升级至下一个未发布版本（如 `0.3.0`）。
