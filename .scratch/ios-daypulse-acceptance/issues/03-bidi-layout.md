# 03: 双向文字排版

**What to build:** 让中英文、阿拉伯文字和数字混排时段落方向与视觉顺序可预测，维护者能按标准语料定位错误。

**Blocked by:** None (can start immediately)

**Status:** done

**Completion:** resolved

关联 iOS 专项规格用户故事 10、22。遵循 ADR-0050。

- [x] 通过公开排版接口验证自动方向、显式从左到右和从右到左段落，覆盖混排数字、标点和嵌套方向变化，核对视觉顺序并保留原文逻辑顺序。
- [x] 采用符合 UAX #9 的实现，优先复用 unicode-bidi。按实现支持的 Unicode 版本固定 BidiTest 和 BidiCharacterTest 的来源与摘要，注明与字素基线的版本差异。
- [x] 离线核对适用条目，分别报告段落方向、嵌入级别和重排的覆盖数、失败数及未覆盖原因。适用断言全部匹配，差异能回溯到语料行。保留 28 条自动方向回归子集，禁止仅据该子集声明完整兼容。
- [x] 核实最低 Rust 版本、目标编译及独立嵌入式默认依赖边界，记录引入排版依赖后的可比产物体积变化。

## Comments

- 2026-12-31：`crates/core/src/text/bidi.rs` 已切换至 `unicode-bidi 0.3.18`（UAX #9），新增 `resolve_bidi_paragraph` 与 `layout_bidi_line_with_direction` 支持自动/显式 LTR/RTL 段落、嵌入级别与视觉重排；`crates/core/tests/unicode_conformance.rs` 已覆盖混排数字/标点/嵌套隔离与 28 条自动方向回归子集，通过 `ironside-core` 全量单测、Clippy 与 iOS Release 交叉构建。待补齐离线 `BidiTest.txt` + `BidiCharacterTest.txt` 语料夹具覆盖报告后关单。

- 2026-12-31 离线 Bidi 全量语料与体积记录补齐，四问全部满足并关单：
  - 实现：`unicode-bidi 0.3.18`，其 `UNICODE_VERSION=(16,0,0)`、`rust-version = 1.47.0`；因此 BiDi 语料固定为 Unicode 16.0.0，与字素基线 Unicode 18.0.0 的版本差异已写入夹具 `README.md` 与测试注释。
  - 固定语料与摘要（均 gzip 存入 `crates/core/tests/fixtures/unicode/16.0.0/`，测试启动时解压并校验解压后 SHA-256 与版本头）：`BidiTest.txt.gz` 来源 <https://www.unicode.org/Public/16.0.0/ucd/BidiTest.txt>，SHA-256 `93e5eb9d88ca89dcf895f5576486a3363762ad2aa8f2db2fa56fe60cb82b9520`；`BidiCharacterTest.txt.gz` 来源 <https://www.unicode.org/Public/16.0.0/ucd/BidiCharacterTest.txt>，SHA-256 `d04a51a90052dcd71c4e91ee5b3a9d973ee35c12406b5a99875ac8163c8f2804`。
  - `BidiTest-16.0.0` 全量离线核对：**490,846** 条数据行按 bitset 展开 **770,241** 个段落模式用例（auto-LTR/LTR/RTL）全部匹配，失败 **0**；覆盖显式嵌入层级断言位置 **1,435,695** 处；X9 移除字符位置 **507,611** 处按语料标记 `x` 跳过层级断言（UAX #9 X9 已移除这些字符，算法不规定其层级/重排位置，属于语料声明的未覆盖项）。
  - `BidiCharacterTest-16.0.0` 全量离线核对：**91,707/91,707** 条用例全部匹配，失败 **0**（含段落方向 0/1/2 与解析后段落层级逐条一致）；层级断言位置 **717,279** 处；X9 移除位置 **224** 处同样跳过。语料头部声明 P1 段落切分、L3 组合字符重排与 L4 镜像不在其断言范围（未覆盖项，已如实记录，不宣称覆盖）。
  - 公开接口用例 `bidi_auto_and_explicit_paragraph_directions_and_reordering` 覆盖自动方向、显式 LTR/RTL、混排数字/标点（数字保持 LTR run）、嵌套 isolate 方向变化、逻辑顺序保留（`char_levels` 按逻辑字符索引、视觉序为字符排列）与视觉 run 顺序断言；28 条自动方向回归子集继续单独保留，**只代表该子集，不据此声明完整兼容**，完整兼容性以上述全量语料结果为依据。
  - 目标与体积：`cargo check -p ironside-core --target aarch64-apple-ios --locked`、`--target aarch64-unknown-linux-ohos --locked` 与 `wasm32-wasip2` release 探针构建通过；同条件体积基线/结果见工单 02 记录（同一探针同时调用 `layout_bidi_line`）；`cargo tree -p ironside-render-embedded --no-default-features --locked` 仍保持零外部依赖。`cargo test -p ironside-core --locked` 与 `cargo clippy -p ironside-core --all-targets --locked -- -D warnings` 通过。
