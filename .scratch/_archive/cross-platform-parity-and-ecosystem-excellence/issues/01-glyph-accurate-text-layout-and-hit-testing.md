# 01: 字形级排版几何协议与文本控件精准命中（清退等宽估算）

**What to build:** 为全框架建立后端无关的字形级富文本排版几何能力，使用户在比例字体、中英混排、多码点 Emoji 与双向文本（BiDi）中点击定位、拖拽选区、上下方向键跨行移动以及唤起 **IME** 候选窗时，光标与选区矩形精准贴合真实字形位置；彻底清退所有文本编辑与阅读控件中的固定等宽比例估算，并确保 **GPU Renderer** 与 **Terminal Renderer** 共享同一套协议且各自保持确定性行为。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 共享核心协议层提供后端无关的多样式富文本段落排版规格与不可变共享排版结果，支持行盒查询、坐标点击命中测试、视觉光标矩形、多段 BiDi 选区矩形以及按视觉水平坐标上下跨行移动（保留既有 **TextMeasurer** 兼容路径且不引入重外部依赖）
- [x] **GPU Renderer** 侧提供带段落级缓存的字形几何实现，支持多样式混排、基线对齐与 UAX #9 双向文本排版
- [x] **Terminal Renderer** 侧提供基于 Unicode 扩展字素簇宽度的确定性单元格排版实现，无头与终端环境零字体引擎依赖
- [x] 单行/多行文本输入框、代码编辑器、可选文本与 Markdown 视图以及 **IME** 几何采集全部切换至真实字形几何查询，全仓彻底移除固定等宽比例估算常量及相应逻辑
- [x] 自动化测试验证在比例字体、中英混排、复合 Emoji 与 BiDi 混排下，点击命中误差 `<= 1.0 logical px`，上下键跨行严格按真实视觉列位置对齐，且全工作区测试与跨平台 Clippy 零警告通过

## Verification

- 2026-12-26: `cargo test -p ironside-widget --test glyph_hit_testing --locked`（5/5）与 `cargo test -p ironside-render-gpu --test glyph_layout_accuracy --locked`（5/5）全绿，全仓确认零残留固定等宽估算常量（`CHAR_ADVANCE_RATIO` / `0.6_f32` / `8.4_f32`）。
