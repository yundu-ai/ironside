# 03 — Streams Standard WPT 级测试矩阵扩充

Status: ready-for-agent

## 目标规范
- **规范**：WHATWG Streams Standard (`https://streams.spec.whatwg.org/`)
- **测试模块**：`crates/testing/tests/whatwg/streams/{mod.rs, active.rs, readable.rs, writable.rs, transform_pipe.rs}`（2 active + 11 spec-gap，125 条表驱动向量）

## 已完成的 WPT 级测试矩阵
- [x] **§4 `ReadableStream` & `ReadableByteStreamController`（WPT `streams/readable-streams/` & `readable-byte-streams/`）**：`start`/`pull`/`cancel` 异步重入顺序、BYOB `respond()`/`respondWithNewView()`、`autoAllocateChunkSize`、零长度 view 拒绝、detached ArrayBuffer 处理、`releaseLock()` 挂起 read 的 reject 语义（45 向量）。
- [x] **§5 `WritableStream`（WPT `streams/writable-streams/`）**：`write`/`close`/`abort` 竞争条件、`abort` 在 `start` 尚未完成时的等待语义、背压 `desiredSize` 与 `ready` Promise 替换时机、`close` 期间 `abort` 优先级（32 向量）。
- [x] **§6–§7 `TransformStream` & `QueuingStrategy`**：`start`/`transform`/`flush`/`cancel` 异常传播方向、`readable` 取消反向传播至 `writable`、自定义 `size()` 返回负值/`NaN`/`Infinity` 抛 `RangeError`（24 向量）。
- [x] **§4.9 `tee()` / `pipeTo()` / `pipeThrough()`**：`preventClose`/`preventAbort`/`preventCancel`/`signal`（已中止与运行中中止）全部组合矩阵、双分支 `tee()` 错峰背压与字节流 `ReadableByteStreamTee`（24 向量）。

## Comments
- 已拆分为 `crates/testing/tests/whatwg/streams/{mod,active,readable,writable,transform_pipe}.rs`（单文件最高 405 行），`cargo clippy -D warnings` 与 `cargo test -p ironside-testing --test whatwg --locked` 全部通过（2 passed, 11 ignored）。
