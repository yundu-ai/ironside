# POC-1 验收报告与性能基线

**日期：** 2026-12-13  
**范围：** `.scratch/poc-1-widget-tree-reactive-runtime/spec.md`（Ticket 01–06 全部完成）  
**基准命令：** `cargo bench -p ironside-runtime --bench runtime_baseline --locked`  
**运行环境：** macOS (`Darwin arm64`)，`rustc 1.100.1 (20ddd0171 2026-11-25)`，`bench` profile（optimized）

---

## 一、性能基线（不作为 CI 硬门槛）

`mount_100_widgets` 将 `Runtime::new()`、输入构造与树析构剥离在计时区间之外，仅测量 `Runtime::mount()` 并在 release 模式下强校验节点数等于 100；亚微秒级基准（更新与事件分发）采用分批采样以消除单次时钟量化误差。

| 基准项 | 场景描述 | 采样规格 | Median | P95 | Mean | Min | 参考量级 |
| ------ | -------- | -------- | -----: | --: | ---: | --: | -------: |
| `mount_100_widgets` | 1 个根 Container + 99 个带 key 响应式子 Component（共 100 Widgets）仅测 `Runtime::mount` | 1,000 × 1 | 38.542 µs | 63.625 µs | 41.777 µs | 31.333 µs | < 1,000 µs (1 ms) |
| `single_signal_update_100_widgets` | 100 Widgets 树内单 Signal 写入 + `Runtime::update()` 仅重建受影响叶子 Widget | 100 × 500 | 0.470 µs | 0.507 µs | 0.473 µs | 0.446 µs | < 1,000 µs (1 ms) |
| `single_event_bubbling_dispatch` | 100 Widgets 树内 5 层祖先链（target → 4 层祖先）`PointerEvent` 冒泡分发（零堆分配） | 100 × 2,000 | 0.126 µs | 0.135 µs | 0.123 µs | 0.113 µs | < 100 µs (0.1 ms) |

> 结论：三项指标均大幅优于参考量级（分别快约 26×、2,100×、790×），可作为 POC-2（Layout）与 POC-3（GPU Renderer）的对比基线。

---

## 二、ADR-008 POC-1 验证项逐项结论

对照 `docs/adr/008-poc-validation-plan.md` 中 POC-1 的验证项与 `spec.md` 通过标准：

| 验证项 | 结论 | 验证依据 |
| ------ | ---- | -------- |
| **Component trait 定义可用** | ✅ 通过 | `ironside_component::Component` 采用 `build(&self, ctx: &mut BuildContext) -> WidgetNode` + 默认空实现 `on_mount`/`on_unmount`，无 `Send + Sync` 约束，支持 `!Send` 的 `Signal`/`Rc`，且 `Box<dyn Component>` 对象安全并兼容 Rust 1.85 MSRV 的 `type_id()`。 |
| **WidgetNode 能表达嵌套结构** | ✅ 通过 | `WidgetNode` 保留 `Empty / Text / Container / Placeholder`，新增支持可选 `key` 的 `Component` 变体（未引入布局或条件变体）；`WidgetId` 全由 `Runtime` 分配，递归实例化产出可按 ID 查询的 `WidgetTree`。11 项 `mount_static_tree` 集成测试通过。 |
| **Signal 更新只重建受影响的 Widget** | ✅ 通过 | `ironside-reactivity` 提供嵌套、去重、重入安全、panic 安全的 `with_observer` 与可取消 `Subscription`（13 项单元测试通过）；`ironside-runtime` 经 `ReactiveAdapter` 自动追踪依赖并在 `Runtime::update()` 批处理自顶向下重建受影响 Widget，未依赖该 Signal 的 Widget 不重建，条件分支动态重算依赖；父重建按 `(key/位置) + TypeId` 保留子 `WidgetId`（含带 key 的 `Placeholder`）、级联卸载移除子树并发布 `WidgetChanges` 变化通知。10 项 `signal_driven_rebuild` + 14 项 `identity_unmount_changes` 集成测试通过。 |
| **Event 冒泡与回流闭环跑通** | ✅ 通过 | `BuildContext::on_event` 在构建期注册处理器且重建后完整替换旧处理器；`Runtime::dispatch_event` 对 `Pointer / Keyboard / Focus` 按 `WidgetId` 零分配沿父链冒泡并支持 `EventPropagation::Stop`，无效/已卸载 ID 返回 `Error::WidgetError`，`WindowEvent` 不参与冒泡；处理器写 `Signal` / `WriteSignal` 或调用父回调后，下一次 `Runtime::update()` 反映到 `WidgetTree` 与变化订阅者。13 项 `event_bubbling_closed_loop` 集成测试通过。 |
| **基准数据已记录** | ✅ 通过 | `crates/runtime/ironside-runtime/benches/runtime_baseline.rs` 已就位并记录上述三项实测基线。 |

---

## 三、与 ADR-008 / ADR-002 的冲突点记录（保留原 ADR 未改写）

遵守 Ticket 06 要求，以下差异仅作显式记录，未悄悄改写既有 ADR 文档：

1. **与 ADR-002 §4（Adapter 封装形态）的差异**
   - **ADR-002 §4**：架构图将 `Adapter` 描绘为位于 `ironside-reactivity` 与 `ironside-runtime` 之间的独立桥接层。
   - **POC-1 实现**：遵循 `spec.md`（「Runtime 侧的 Adapter」），将 `ReactiveAdapter` 实现为 `ironside-runtime` 内部模块 `adapter.rs`（`runtime.rs` 不直接导入 `ironside-reactivity`，但 `ironside-runtime` crate 依赖 `ironside-reactivity`）。`ironside-reactivity` 本身保持零依赖，完全满足 ADR-002 §1 的独立性要求。若后续需要对接多套响应式引擎，可将 `adapter.rs` 抽为独立桥接 crate。

2. **与 ADR-002 §3（`Signal` Send/Sync 策略）的差异**
   - **ADR-002 §3**：表格中 `Signal (default)` 的 `Send / Sync` 标注为“根据 T”。
   - **POC-1 实现**：遵循 `GLOSSARY.md` 与 `spec.md`，默认 `Signal<T>` 基于 `Rc<SignalInner<T>>` 实现，固定为 `!Send + !Sync`（仅限 UI 线程）；跨线程信号 `Signal::async` 明确列在 POC-1 Out of Scope，留待后续阶段实现。

3. **与 ADR-008（POC-1 示意 API 与覆盖率门槛）的差异**
   - **推送 vs 显式刷新模型**：ADR-008 示例使用 `create_widget(move || ...)` + `signal.read()` + 写入即向 `channel` 推送；POC-1 按 `spec.md` 采用 `Component` trait + `Signal::get()` + 显式 `Runtime::update()` 刷新（实现自动批处理与确定性测试）+ `Runtime::subscribe_changes` 变化通知。
   - **覆盖率量化门槛**：ADR-008 通过标准写了“单元测试覆盖率 > 80%”。本机与仓库当前尚未安装或配置覆盖率工具（未检测到 `cargo-llvm-cov`、`cargo-tarpaulin`、`llvm-cov`），也尚未建立 CI 流水线；POC-1 通过 62 项核心层测试（`ironside-reactivity` 13 + `ironside-runtime` 49，全 workspace 共 84 项测试全部通过）覆盖全部 Spec 验收场景，实际行覆盖率百分比尚未通过工具实测，建议在接入 CI 时补齐覆盖率采集或按需修订 ADR-008。

---

## 四、未改动既有 Crate 的历史编译警告记录

本次 POC-1 涉及的 5 个 crate（`ironside-reactivity`、`ironside-component`、`ironside-widget`、`ironside-runtime`、`ironside-ui`）在 `cargo clippy --no-deps --all-targets -- -D warnings` 下均为 **0 警告**。未改动的 4 个历史骨架 crate 存在以下 5 条既有警告（按 Surgical Changes 未作顺带修改）：

1. `crates/platform/ironside-platform/src/lib.rs:141`：`unexpected_cfgs`（`#[cfg(feature = "winit")]`）
2. `crates/platform/ironside-platform/Cargo.toml:12`：`unused_dependencies`（`winit`）
3. `crates/render/ironside-render-gpu/src/lib.rs:19`：`dead_code`（字段 `texture_format` 未读取）
4. `crates/foundation/ironside-geometry/Cargo.toml:11`：`unused_dependencies`（`ironside-types`）
5. `crates/layout/ironside-layout/Cargo.toml:15`：`unused_dependencies`（`taffy`）
