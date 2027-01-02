# WHATWG 剩余 6 项规范 WPT 级高密度测试矩阵待办规格

> **背景**：在 `crates/testing/tests/whatwg/`（commit `9bdb168`）中，全部 23 项 WHATWG Living Standards 已接入 Ironside 真实生产 API 与 Option A `#[ignore = "spec gap: ..."]` 缺口追踪。其中 17 项核心/硬件规范已打透至 WPT 级别；其余 6 项规范现已按本规格与工单 `01`–`06` 全部扩充为 **WPT 级别高密度子目录测试矩阵**（全套 `whatwg` 套件现为 **103 active + 122 spec-gap = 225 个测试函数**）。

## 目标规范与工单索引

| 序号 | 规范 | 测试模块目录 | 完成状态（Active / Spec-Gap / 表驱动向量） | 工单 |
| :--- | :--- | :--- | :---: | :--- |
| 01 | **Compression** (`https://compression.spec.whatwg.org/`) | `crates/testing/tests/whatwg/compression/{mod,active,gzip,deflate,streaming}.rs` | 2 / 9（107 条 gap 向量） | [01-compression-wpt.md](issues/01-compression-wpt.md) |
| 02 | **MIME Sniffing** (`https://mimesniff.spec.whatwg.org/`) | `crates/testing/tests/whatwg/mimesniff/{mod,active,parse,patterns,compute}.rs` | 4 / 11（474 条向量：45 active + 429 gap） | [02-mimesniff-wpt.md](issues/02-mimesniff-wpt.md) |
| 03 | **Streams** (`https://streams.spec.whatwg.org/`) | `crates/testing/tests/whatwg/streams/{mod,active,readable,writable,transform_pipe}.rs` | 2 / 11（125 条 gap 向量） | [03-streams-wpt.md](issues/03-streams-wpt.md) |
| 04 | **URL** (`https://url.spec.whatwg.org/`) | `crates/testing/tests/whatwg/url/{mod,active,parser,host_idna,search_params}.rs` | 2 / 9（151 条 gap 向量） | [04-url-wpt.md](issues/04-url-wpt.md) |
| 05 | **URLPattern** (`https://urlpattern.spec.whatwg.org/`) | `crates/testing/tests/whatwg/urlpattern/{mod,active,components,syntax}.rs` | 2 / 7（103 条向量：16 active + 87 gap） | [05-urlpattern-wpt.md](issues/05-urlpattern-wpt.md) |
| 06 | **Web IDL** (`https://webidl.spec.whatwg.org/`) | `crates/testing/tests/whatwg/webidl/{mod,active,primitives,strings_and_errors,composite}.rs` | 2 / 15（332 条向量：10 active + 322 gap） | [06-webidl-wpt.md](issues/06-webidl-wpt.md) |

## 统一工程与验收红线

1. **零玩具实现（Zero Toy Oracles）**：所有 active 测试必须调用 Ironside 真实生产 API；尚未在生产 crate 中实现的规范条款继续使用 Option A `#[ignore = "spec gap: WHATWG <Spec> §<Section> — ..."]`。
2. **模块化与 500 行红线**：每项规范扩充到 WPT 级后按章节拆分为子目录模块（`<spec>/{mod,...}.rs`），单文件严格 `<= 500` 行，零 `module_inception`，零 `#[path = "..."]`。
3. **验证命令**：
   ```bash
   cargo fmt --all -- --check
   cargo clippy -p ironside-testing --test whatwg --locked -- -D warnings
   cargo test -p ironside-testing --test whatwg --locked
   cargo test -p ironside-testing --test whatwg --locked -- --list --ignored
   ```
