# 03: 标准 SVG 子集到 `VectorGraphicData` 确定性解析转换器

**What to build:** 实现纯 Rust、零 C/FFI 依赖的标准 SVG 子集到 `VectorGraphicData` 确定性解析器（位于第 3 层 `crates/engine/src/vector/` 可选 `svg` feature，并由第 4 层 `crates/render-gpu` `svg` feature 重导出），将 `<svg viewBox>`、`<title>`、`<desc>`、`<rect>`、`<circle>`、`<line>`、`<path>`、`<text>` 与颜色/线宽/字号属性准确映射为统一 **VectorGraphic** 语义结构，同时建立明确的安全拦截与不支持元素降级策略。

**Blocked by:** `01: 核心媒体 Provider 契约、矢量样式属性与 SceneBuilder 管线贯通`

**Status:** done

## 实现范围

- [x] 在根目录 `Cargo.toml`、`crates/engine/Cargo.toml` 与 `crates/render-gpu/Cargo.toml` 接入纯 Rust 轻量依赖 `roxmltree` 与 `svgtypes`：
  - `crates/engine` 新增可选特性 `svg = ["dep:roxmltree", "dep:svgtypes"]`（默认关闭，保持最小无头/布局构建零额外依赖）
  - `crates/render-gpu` 新增特性 `svg = ["ironside-engine/svg"]`（并随 `default = ["vector", "svg"]` 启用，在 `ironside_render_gpu::svg` 重导出公开 API），保持第 4 层零横向依赖
- [x] 在 `crates/engine/src/vector/`（每文件严格 ≤ 500 行）拆分实现 `mod.rs`、`svg.rs` 与 `tests.rs`：
  - `SvgParseOptions`：配置 `unsupported_policy`（`Strict` / `SkipWithWarnings`）、`max_bytes`（默认 256 KiB）、`max_primitives`（默认 2048）、`max_depth`（默认 32）
  - `SvgParseResult { graphic: VectorGraphicData, warnings: Vec<SvgWarning> }` 与确定性 `SvgParseError`（XML 语法错误、`MissingViewBox`、`InvalidAttribute`、`InvalidPathData`、`ForbiddenElement`、`UnsupportedElement`、`UnsupportedAttribute`、`LimitExceeded`）
  - 根 `<svg>` 解析：`viewBox` 优先（支持空格/逗号分隔），缺失时回退数值 `width`/`height`；提取直接子 `<title>`（回退 `aria-label`/`id`/`"Untitled"`）与 `<desc>`
  - 图元解析：支持 `<rect>`、`<circle>`、`<line>`、`<path>`（使用 `svgtypes::PathParser` 预校验 `d` 语法）、`<text>` 及无 `transform` 的 `<g>` 分组属性继承；提取每图元语义 `label`（`aria-label`/`data-label`/子 `<title>`/`id`）
  - 样式解析：支持 `fill`（含 `none`、`#RGB`/`#RRGGBB`/`#RRGGBBAA`、`rgb(...)`、SVG 命名色）、`fill-opacity`、`stroke`、`stroke-opacity`、`stroke-width`、`font-size`
  - 安全与不支持处理：无条件拒绝 `<script>`、`<foreignObject>`、外链 `<image>` 及 XML DTD/实体展开；对 `<filter>`、`<mask>`、`<linearGradient>`、`<use>`、`<animate>`、`transform` 等按 `Strict` 报错或按 `SkipWithWarnings` 跳过并保留 `<title>`/`<desc>` 与已支持图元

## 架构边界与关键文件

- **解耦图形后端**：解析器归属第 3 层 `crates/engine` 可选 `svg` feature 并由 `crates/render-gpu` 重导出，避免无头 **KernelApp** 与 **Terminal Renderer** 为读取 SVG 语义元数据而被迫链接 `wgpu`
- **重点锚定与新增文件**（全部单文件严格 ≤ 500 行）：
  - 修改：根目录 `Cargo.toml`、`crates/engine/Cargo.toml`、`crates/engine/src/lib.rs`、`crates/render-gpu/Cargo.toml`、`crates/render-gpu/src/lib.rs`
  - 新增：`crates/engine/src/vector/{mod,svg,tests}.rs`
- **安全与确定性红线**：
  - `roxmltree` 默认禁用 DTD 与外部实体展开，彻底隔离 XXE / Billion Laughs；无条件拒绝 `<script>`、`<foreignObject>` 与外链 `<image>`
  - 同输入 SVG 多次解析产出字节级一致的 `VectorGraphicData` 与告警顺序，严格执行 `max_bytes`、`max_primitives`、`max_depth`

## 验收与测试标准

- [x] 单元测试（`crates/engine/src/vector/tests.rs`）：覆盖全部 5 类图元与 `<g>` 继承、多种颜色与透明度格式、非法数值/负半径/畸形 `d` 路径、`Strict` 拒绝与 `SkipWithWarnings` 保留元数据告警、危险标签拒绝与资源上限拦截
- [x] 契约与跨端回归：验证 SVG 解析生成的 `VectorGraphicData` 序列化后通过 `ironside-protocol` JSON Schema Draft 2020-12 校验；验证同一解析结果既可被 `TerminalRenderer` 输出 `[vector:<title> ... - <desc>]` 摘要，也可被 `GpuRenderer` 渲染为预期几何像素（在 Issue 05 联合验证）

## 门禁清单

- [x] `cargo fmt --all -- --check`
- [x] `cargo check -p ironside-engine --no-default-features` 与 `cargo test -p ironside-engine --features svg --locked`
- [x] 本机、Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [x] `cargo test --workspace --locked` 且新增/修改生产源文件全部严格 ≤ 500 行

## Comments
