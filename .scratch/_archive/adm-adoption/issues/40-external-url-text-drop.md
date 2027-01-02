# 40: 外部拖入 URL 与文本（平台原生）

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 实现 ADR-0016 保留的 `DropPayload::Url`/`Text`（缺口 D）。

**Blocked by:** 10

**Status:** done

- [x] macOS `NSDraggingDestination`、Windows `IDropTarget`、Linux XDND/Wayland 载荷解码与平台描述（`crates/platform/src/drop.rs`，支持 `text/uri-list`、`file://`、`http(s)://`/`magnet:` 与纯文本分类）
- [x] 零新增外部依赖
- [x] 三目标交叉 clippy 通过（macOS / Linux / Windows）；原生窗口拖拽实操留作手动验收
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/platform/src/drop.rs`：`NativeDropBackend`、`decode_uri_list`（RFC 2483 + percent decoding）与 `classify_dropped_text`，扩展 `PlatformFileDrop::{HoveredUrl, DroppedUrl, HoveredText, DroppedText}` 并在 `Application::handle_platform_event` 中映射为 `DropPayload::Url`/`Text`。
- 零新增外部依赖，三目标交叉 clippy 与离线单元测试全部通过。
