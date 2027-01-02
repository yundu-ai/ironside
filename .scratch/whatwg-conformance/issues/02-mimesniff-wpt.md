# 02 — MIME Sniffing Standard WPT 级测试矩阵扩充

Status: ready-for-agent

## 目标规范
- **规范**：WHATWG MIME Sniffing Standard (`https://mimesniff.spec.whatwg.org/`)
- **测试模块**：`crates/testing/tests/whatwg/mimesniff/{mod.rs, active.rs, parse.rs, patterns.rs, compute.rs}`（4 active + 11 spec-gap，474 条表驱动向量）

## 已完成的 WPT 级测试矩阵
- [x] **§4.4 `#parse-a-mime-type`（WPT `mimesniff/mime-types/`）**：HTTP whitespace 全集合（`0x09`/`0x0A`/`0x0D`/`0x20`）、HTTP token code point 边界、非法引号未闭合、反斜杠尾部转义、多参数重复键首值胜出、空参数值丢弃、序列化往返（§4.5）。
- [x] **§3 `#binary-data-byte`**：完整 `0x00..=0xFF` 256 字节全量真值表与 UTF-8 多字节序列判定。
- [x] **§6.1–§6.4 魔数模式匹配**：补齐所有音频/视频容器（MP4 `ftyp` 偏移与品牌、WebM EBML、MP3 无 ID3 帧同步全边界、AIFF、AVI、MIDI）、全部字体签名（EOT/TTF/OTF/WOFF/WOFF2）、归档（GZIP `application/x-gzip` vs `application/gzip` 差量、ZIP、RAR）以及掩码位（`0xDF` 大小写忽略）精确测试。
- [x] **§7 `#rules-for-identifying-an-unknown-mime-type` 与 `nosniff`**：HTML 标签嗅探（`<!DOCTYPE HTML`、`<HTML`、`<HEAD`、`<SCRIPT`、`<IFRAME`、`<H1`、`<!--`）、XML/PDF/PostScript、UTF-16BE/LE BOM、以及各类上下文（image/audio-video/font/script/style）下的嗅探分支。

## Comments
- 已拆分为 `crates/testing/tests/whatwg/mimesniff/{mod,active,parse,patterns,compute}.rs`（单文件最高 445 行），`cargo clippy -D warnings` 与 `cargo test -p ironside-testing --test whatwg --locked` 全部通过（4 passed, 11 ignored）。
