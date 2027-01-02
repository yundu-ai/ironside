# 04 — URL Standard WPT 级测试矩阵扩充

Status: ready-for-agent

## 目标规范
- **规范**：WHATWG URL Standard (`https://url.spec.whatwg.org/`)
- **测试模块**：`crates/testing/tests/whatwg/url/{mod.rs, active.rs, parser.rs, host_idna.rs, search_params.rs}`（2 active + 9 spec-gap，151 条表驱动向量）

## 已完成的 WPT 级测试矩阵
- [x] **§4.3 Basic URL Parser（对标 WPT `url/resources/urltestdata.json`）**：C0 控制字符与 Tab/LF/CR 剥离、相对 URL 解析全矩阵（scheme-relative、path-absolute、path-relative、query-only、fragment-only）、opaque path（`mailto:`/`data:`/`javascript:`/`about:blank`）、非特殊 scheme vs 特殊 scheme 差异（38 向量）。
- [x] **`file:` URL 专项**：Windows 盘符（`file:///C:/`、`file:///C|/foo`、`file://localhost/C:/`）、UNC 路径、反斜杠归一化、dot-segments 不越过盘符根（16 向量）。
- [x] **§3.5 Host & IDNA/Punycode（对标 WPT `url/resources/toascii.json`）**：IPv4 4 进制混合/溢出/空段/尾部单点与双点、IPv6 全压缩/嵌套 IPv4/非法字符、IDNA UTS #46（`CheckHyphens`/`CheckBidi`/Punycode 往返/forbidden domain code points，55 向量）。
- [x] **§1.3 Percent-encoding & §5–§6.2 `URLSearchParams`**：全部 7 组 encode set 边界字节表、`URLSearchParams` 构造（字符串/序列/映射、`+` 与 `%20`、`sort()` UTF-16 code unit 排序、`size`、`delete(name, value)`、`has(name, value)`，42 向量）。

## Comments
- 已拆分为 `crates/testing/tests/whatwg/url/{mod,active,parser,host_idna,search_params}.rs`（单文件最高 372 行），`cargo clippy -D warnings` 与 `cargo test -p ironside-testing --test whatwg --locked` 全部通过（2 passed, 9 ignored）。
