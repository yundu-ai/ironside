# 02: Unicode 字素编辑

**What to build:** 让用户用核心编辑器移动光标、选择、删除和撤销时始终得到完整的扩展字素，允许在无设备环境离线复现。

**Blocked by:** None (can start immediately)

**Status:** done

**Completion:** resolved

关联 iOS 专项规格用户故事 9、22。遵循 ADR-0050。

- [x] 通过公开编辑接口验证正反向移动、扩选、退格和向前删除共用 unicode-segmentation 的扩展字素边界。保留 UTF-8 字节偏移，分词行为独立验证。
- [x] 固定 Unicode 18.0.0 GraphemeBreakTest 的来源、版本和摘要。常规 CI 离线逐行双向核对完整边界，853/853 匹配。报告失败行、预期边界和实际边界，缺语料不得跳过后判通过。
- [x] 覆盖分解韩文、天城文、阿拉伯附标、国旗及 ZWJ 序列的移动、删除与撤销。对依次为 a、ZWJ、b 的文本，末尾退格只删除 b，撤销恢复原文。
- [x] 验证依赖兼容仓库最低 Rust 版本和目标编译约束，按相同构建条件记录桌面、移动与无头产物体积变化。独立嵌入式渲染器保持默认零依赖。

## Comments

- 2026-12-31：`crates/core/src/text/boundaries.rs` 已切换至 `unicode-segmentation 1.14.0`（`GraphemeCursor`，Unicode 18.0.0 UAX #29），新增 `crates/core/tests/unicode_conformance.rs` 验证正反向字素边界、`a + ZWJ + b` 退格仅删 `b` 与撤销恢复、分解韩文/天城文/阿拉伯附标/国旗/ZWJ 序列，通过 `cargo test -p ironside-core --locked`、`cargo clippy -p ironside-core --all-targets --locked -- -D warnings` 与 `aarch64-apple-ios --release` 构建；`cargo tree -p ironside-render-embedded --no-default-features --locked` 验证嵌入式渲染器保持零外部依赖。待补齐仓库内固定校验摘要的 Unicode 18.0.0 `GraphemeBreakTest.txt` 853/853 语料离线夹具后关单。

- 2026-12-31 离线语料夹具与体积记录补齐，四问全部满足并关单：
  - 固定语料 `crates/core/tests/fixtures/unicode/18.0.0/GraphemeBreakTest.txt.gz`（来源 <https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt>，Unicode 18.0.0，解压后 SHA-256 `b0cf047ee94485bbdc846de2b902f5f8a815f6b674f9d04223cddadd91c9df31`，测试启动时解压并校验摘要与 `# GraphemeBreakTest-18.0.0.txt` 头）；来源/版本/摘要/许可与 BiDi 版本差异记录于夹具 `README.md`。
  - `cargo test -p ironside-core --test unicode_grapheme_conformance --locked -- --nocapture`：**853/853** 行全部匹配，正反向共用边界断言 **2400** 处，零失败；覆盖 `a + ZWJ + b` 末尾退格仅删 `b` 且撤销恢复、分解韩文/天城文/阿拉伯附标/国旗/ZWJ 移动删除撤销；分词行为继续由既有 `TextEditor` 单词边界用例独立验证。
  - 依赖与目标：`unicode-segmentation 1.14.0` 声明 `UNICODE_VERSION=(18,0,0)`、`rust-version = 1.85.0`，与仓库 MSRV `1.85` 一致；`cargo check -p ironside-core --target aarch64-apple-ios --locked` 与 `--target aarch64-unknown-linux-ohos --locked` 通过。
  - 同条件体积对比（同源探针 `size_probe` 调用 `next_grapheme_boundary` + `layout_bidi_line`，`--release`，`lto=false`/`codegen-units=16`/`panic=abort`/`strip=false`，基线为 crates.io `ironside-core 0.6.0` 旧实现）：桌面 `aarch64-apple-darwin` `20,607,896 → 20,875,784`（+267,888 B，+1.30%）；移动 `aarch64-apple-ios` `20,309,432 → 20,575,928`（+266,496 B，+1.31%）；无头/WASI `wasm32-wasip2` `14,631,016 → 14,861,070`（+230,054 B，+1.57%）。`cargo tree -p ironside-render-embedded --no-default-features --locked` 仅显示自身包，嵌入式渲染器保持零外部依赖。
  - `cargo test -p ironside-core --locked`（86+4+6+4 及其它目标全通过）与 `cargo clippy -p ironside-core --all-targets --locked -- -D warnings` 通过。
