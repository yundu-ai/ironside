# Ironside 公开可复现性能、内存与包体基准报告

> 本文档中**所有数据均为本机 `--release` 模式真实实跑结果**，附完整复现命令与源码定位。
> 为保持工程诚实，本文档**不收录任何未经同机、同场景、同构建配置实测的竞品跑分对比**。

---

## 1. 测试环境与工具链

| 项目 | 实测环境 |
| :--- | :--- |
| **Ironside 版本** | `v0.7.0`（Rust Edition 2024） |
| **测试日期** | `2026-12-29` |
| **主机与架构** | Apple M3 Pro（12 核 CPU，ARM64 `aarch64-apple-darwin`） |
| **系统内存** | `18 GiB`（`19,327,352,832 bytes`） |
| **操作系统** | macOS `27.0.1`（Build `26A434`，Darwin `27.0.0`） |
| **GPU 后端** | `wgpu 26.0.1` → Apple Metal（无头离屏渲染） |
| **Rust 工具链** | `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| **构建配置** | 默认 Cargo `--release`（`opt-level = 3`，未开启 LTO 或 `opt-level = "z"`） |
| **测试字体** | 内嵌开源字体 `EMBEDDED_TEST_FONT_TTF`（`Tuffy.ttf`），避免宿主机系统字体差异 |

---

## 2. 一键复现命令

```bash
# 1) 公开 6 大核心性能基准套件（单线程串行执行，避免跨用例 CPU/GPU 争抢）
cargo test --release -p ironside-testing --test public_benchmarks --locked -- --nocapture --test-threads=1

# 2) CI 6 项性能与体积预算门禁（ADR-0037 §4）
cargo run -p ironside-xtask --locked -- budget
cargo run -p ironside-xtask --locked -- budget --json

# 3) Release 二进制包体实测（未剥离 & strip 后）
cargo build --release -p ironside --example counter --locked
# macOS，使用临时副本测量，保留原始二进制
sample=$(mktemp)
strip -o "$sample" target/release/examples/counter
wc -c target/release/examples/counter "$sample"
rm "$sample"
cargo build --release -p ironside-cli --bin is --locked
```

基准测试源码位于 [`crates/testing/tests/public_benchmarks.rs`](../crates/testing/tests/public_benchmarks.rs)（零新增第三方基准依赖）。

---

## 3. 核心运行时与 GPU 实测结果（`--release`）

以下数据来自单次串行实跑 `cargo test --release -p ironside-testing --test public_benchmarks --locked -- --nocapture --test-threads=1` 的原始输出：

| # | 基准场景 | 规模 / 样本 | P50 | P95 | P99 | Mean | 关键结构指标 |
| :-: | :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| **1** | **10,000 行变高虚拟列表滚动**（重建 + 增量 Taffy 布局 + `SceneBuilder`） | `10,000` 行 / `60` 步 | `185.29 µs` | `213.46 µs` | `539.92 µs` | `187.15 µs` | 峰值挂载节点 = **`47`**（常数窗口，覆盖 0%→50%→100%） |
| **2** | **1,000 节点树单 Signal 精准局部更新**（重建 + 增量布局 + 构场景全管线） | `1,000` 节点 / `100` 次 | `288.62 µs` | `524.96 µs` | `661.79 µs` | `329.75 µs` | 脏节点数 = **`1`**（仅局部叶子），输出 `1,000` draw calls |
| **3a** | **1,000 卡片 `RenderScene` O(1) `DrawMeta` 构建与全量索引查询** | `2,000` draw calls / `100` 次 | `58.79 µs` | `68.21 µs` | `94.12 µs` | `60.85 µs` | `draw_meta` 紧凑槽位 = `2,000`，O(1) 密集索引命中 |
| **3b** | **1,000 卡片 `dirty_diff` 帧间差分（单卡片变更）** | `2,000` draw calls / `100` 次 | `106.50 µs` | `131.17 µs` | `188.21 µs` | `110.25 µs` | 精准输出 **`1`** 个合并脏矩形（`DirtyRegions::Regions`） |
| **3c** | **1,000 卡片 `dirty_diff` 帧间差分（无变更快速路径）** | `2,000` draw calls / `100` 次 | `20.08 µs` | `24.04 µs` | `31.83 µs` | `21.00 µs` | 直接命中 `DirtyRegions::Clean` |
| **4a** | **原生 `DrawCall::RichText` 多样式段落排版 + 无头 Metal GPU 稳态纯提交** | `24` 富文本段（`55` draw calls）/ `30` 帧 | `2,698.38 µs` (`2.70 ms`) | `5,401.96 µs` | `5,559.96 µs` | `3,269.07 µs` | 磁盘 `PipelineCache` 热态冷启动 `80.84 ms`（首次未缓存 `525.94 ms`） |
| **4b** | **原生 `DrawCall::RichText` 无头 Metal GPU 稳态完整 RGBA 回读** | `600×900` RGBA8 / `15` 帧 | `5,418.46 µs` (`5.42 ms`) | `7,271.67 µs` | `7,271.67 µs` | `6,047.04 µs` | 含 GPU 光栅化 + CPU staging buffer 回读拷贝，像素非空校验通过 |
| **5** | **`AgentKernel` 确定性 Action 派发 + `SemanticTree` 投影** | `51` 语义节点 / `1,000` 次 | `39.42 µs` | `123.29 µs` | `422.54 µs` | `66.39 µs` | 实测吞吐量 = **`15,021 ops/sec`**（无争抢基准达 `26,200 ops/sec`） |
| **6** | **静息 5 秒零空转帧（1,000 节点静态树）** | `5 s`（`50 × 100 ms` 步进） | — | — | — | — | 触发帧数 = **`0`**，`next_deadline_ns() == None` |

> 注：在无头 GPU 场景下，桌面与移动真机实际呈递走 swapchain / `CAMetalLayer` 直接提交（不需要 `render_to_rgba` 的 CPU 回读拷贝）；上述 4a 为纯提交延迟，4b 为包含同步回读拷贝的保守上界。

---

## 4. 原生二进制包体与平台切片依赖实测

以下为本机默认 `--release`（未开启 LTO / `opt-level = "z"`）构建产物实测：

| 产物 | 目标 | 未剥离体积 | `strip` 后体积 | 包含能力范围 |
| :--- | :--- | ---: | ---: | :--- |
| `ironside` 示例 `counter` | `aarch64-apple-darwin` | `13,704,352 bytes` (`13.07 MiB`) | `10,671,536 bytes` (`10.18 MiB`) | 单一公开入口 `wgpu`/Metal GPU 渲染 + `cosmic-text` 排版 + Taffy 布局 + `winit` 原生窗口 + 默认 `a11y-accesskit` + `AgentKernel` |
| `ironside-ui` 示例 `hello-rsx` | `aarch64-apple-darwin` | `14,068,608 bytes` (`13.42 MiB`) | `10,915,552 bytes` (`10.41 MiB`) | 完整仓内展示门面 `wgpu`/Metal GPU 渲染 + `cosmic-text` 排版 + Taffy 布局 + `winit` 原生窗口 + `AgentKernel` |
| `is` (`ironside-cli`) | `aarch64-apple-darwin` | `14,596,240 bytes` (`13.92 MiB`) | `10,957,696 bytes` (`10.45 MiB`) | `clig.dev` CLI + MCP `2026-07-28`（stdio + `axum`/`tokio` HTTP）+ 22 份 Draft 2020-12 Schema + Devtools |

**编译期 Platform Slice 依赖裁剪（来自 `xtask budget` 实测）**：

- 桌面默认配置（`ironside-ui`）：`238 crates`
- 最小移动切片（`ironside-ui --target aarch64-apple-ios --no-default-features --features bitmap,mobile-bridge`）：**`134 crates`**（剔除 `winit`、桌面窗口服务与非目标平台后端，共裁剪 **`104` 个 crate / `-43.7%`**）
- 移动端 `aarch64-apple-ios` Release 静态库预算目标：`stripped <= 8.00 MiB`（`8,388,608 bytes`）

---

## 5. 测试方法学

1. **10,000 行变高虚拟列表（`bench_1`）**：
   - 使用 `VariableHeightIndex`（Fenwick Tree $O(\log N)$ 前缀和索引），共 `10,000` 行，基础行高 `36 px`，每 3 行中 1 行为 `68 px`（总逻辑高度 `466,688 px`），`overscan = 3`。
   - 先热身 5 步，再在列表头部（0%）、中部（50%）与尾部（100%，覆盖第 10,000 行）执行 60 次跳转与滚动，每步完整计时 `Runtime::update` → `LayoutTree::sync_changes` → `LayoutTree::compute`（真实 `CosmicTextMeasurer`）→ `SceneBuilder::build`。
2. **1,000 节点单 Signal 局部更新（`bench_2`）**：
   - 挂载 999 个静态文本节点 + 1 个独立订阅 `Signal<u64>` 的叶子组件 `ReactiveLeaf`。
   - 热身 5 次后连续修改该 `Signal` 100 次，断言每次变动仅触及局部叶子（`dirty_nodes == 1`），并完整计入重建、Taffy 增量同步/布局与 1,000 图元 `SceneBuilder::build` 全链路耗时。
3. **`RenderScene` O(1) `DrawMeta` 与 `dirty_diff`（`bench_3`）**：
   - 构造 1,000 张卡片（`2,000` 条 `DrawCall`：`Rectangle` + `Text`），附加圆角、透明度、变换与 `SceneTextStyle` 元数据并验证 O(1) 密集索引 `draw_meta_for` 查询；随后仅修改第 500 号卡片，验证 `diff_render_scenes` 精准收敛到 `1` 个合并脏矩形，并单独测量相同帧的 `Clean` 快速路径。
4. **原生 `DrawCall::RichText` 与无头 GPU 稳态提交（`bench_4`）**：
   - 构造含 24 段多样式 `DrawCall::RichText`（每段混排粗体、斜体、下划线、删除线、等宽行内代码背景、多色 span 及 `box_width` 折行约束）与圆角卡片/阴影/裁剪的 `600×900` 场景，热身 5 帧后分别测量 30 帧纯提交（`submit_headless_frame`）与 15 帧完整回读（`render_to_rgba`）。
5. **`AgentKernel` 确定性派发与语义投影（`bench_5`）**：
   - 启用 `CapabilityPolicy::default_deny()` + 显式 `ActorKind::Agent` 授权规则，热身 50 次后连续执行 1,000 次 `AgentKernel::dispatch`，单次计入权限评估、参数校验、状态变更、Revision 递增、Action Log 追加与完整 51 节点 `SemanticTree` 重建投影。
6. **静息零空转（`bench_6`）**：
   - 挂载 1,000 节点静态树，断言 `next_deadline_ns() == None`，随后以 `100 ms` 步长推进虚拟时钟至 `5,000 ms`，断言全程触发帧数严格为 `0`。

---

## 6. 与 `xtask budget` CI 质量门禁的关系

Ironside 将性能度量清晰划分为「**公开基准报告**」与「**CI 硬门禁拦截**」两层：

- **公开基准套件（`crates/testing/tests/public_benchmarks.rs`）**：
  - 面向开发者与外部复现，覆盖 6 大核心子系统（含 `DrawMeta`、`dirty_diff`、`DrawCall::RichText` 与 `AgentKernel` 吞吐量），侧重 P50/P95/P99 精细分布与正确性不变量断言，不因共享 Runner 短时抖动误报失败。
- **CI 6 项硬预算门禁（`crates/testing/tests/perf_budgets.rs` + `cargo run -p ironside-xtask --locked -- budget`）**：
  - 在 CI 中强制守卫性能回归红线（Release 模式下：10k 变高滚动 P99 `<= 4,000 µs`、千节点局部更新中位数 `<= 1,500 µs`、静息 5s `0` 帧、86 图元混合中英/Emoji 业务屏 GPU 冷启动 `<= 3,000 ms` 与稳态纯提交 P99 `<= 50,000 µs` / 回读 P99 `<= 250 ms`），并联动审计移动最小切片依赖数与 `aarch64-apple-ios` 静态库 `<= 8.00 MiB` 体积预算（`--strict-size`）。

本机同步执行 `cargo run -p ironside-xtask --locked -- budget` 实测全部 5 项运行时预算均大幅优于红线（10k 变高滚动 P99 `650 µs` vs `4,000 µs`、千节点中位数 `287 µs` vs `1,500 µs`、静息 `0` 帧、86 图元业务屏冷启动 `937 ms` vs `3,000 ms`、稳态纯提交中位数 `659 µs` / 回读中位数 `1.791 ms`）。
