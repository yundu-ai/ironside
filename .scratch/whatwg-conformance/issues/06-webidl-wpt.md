# 06 — Web IDL Standard WPT 级测试矩阵扩充

Status: ready-for-agent

## 目标规范
- **规范**：WHATWG Web IDL Standard (`https://webidl.spec.whatwg.org/`)
- **测试模块**：`crates/testing/tests/whatwg/webidl/{mod.rs, active.rs, primitives.rs, strings_and_errors.rs, composite.rs}`（2 active + 15 spec-gap，332 条表驱动向量）

## 已完成的 WPT 级测试矩阵
- [x] **§3.2 原始数值类型全矩阵（对标 WPT `webidl/ecmascript-binding/`）**：`byte`/`octet`/`short`/`unsigned short`/`long`/`unsigned long`/`long long`/`unsigned long long`（含 `2^53 - 1` 精度边界）、`float`/`unrestricted float`/`double`/`unrestricted double`（`-0.0` 归一化、`NaN`/`±Infinity` 拒绝）、`[EnforceRange]` 与 `[Clamp]`（含 IEEE 754 银行家偶数舍入，163 向量）。
- [x] **§3.2.10–§3.2.12 字符串类型与 `[LegacyNullToEmptyString]`**：`DOMString`、`ByteString`（`>0xFF` 抛 `TypeError`）、`USVString`（高位孤立代理、低位孤立代理、反序代理对、合法代理对保持不变，46 向量）。
- [x] **§2.8.1 & §4.4 `DOMException`**：全部标准错误名、历史数字 `code`（`1..=25` 与 `0`）以及自定义 `name`/`message` 构造行为（46 向量）。
- [x] **§3.2.17–§3.2.25 复合类型与重载解析（§3.7.3）**：`dictionary` 继承字段求值顺序（字典序 + 基类优先）、`required` 缺失抛 `TypeError`、nullable `T?`、`sequence<T>`/`FrozenArray<T>`/`record<K, V>`（重复键覆盖与顺序）、union 类型扁平化与区分集（distinguishable types）、函数重载决议矩阵（67 向量）。

## Comments
- 已拆分为 `crates/testing/tests/whatwg/webidl/{mod,active,primitives,strings_and_errors,composite}.rs`（单文件最高 399 行），`cargo clippy -D warnings` 与 `cargo test -p ironside-testing --test whatwg --locked` 全部通过（2 passed, 15 ignored）。
