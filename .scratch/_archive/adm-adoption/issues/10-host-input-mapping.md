# 10: 宿主输入映射：winit、crossterm 与 AppController

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 把三个宿主的原始输入完整映射到新事件模型，并接入时钟与 IME。

**Blocked by:** 08, 09

**Status:** done

- [x] `ironside-platform` 的 `InputEvent` 增加 `Ime`、`FileDrop`、`PointerEntered`/`PointerLeft`，转发 `Up`/`Move`/滚轮
- [x] `WinitHost`/`Application` 转发全部指针、滚轮、IME、文件拖放事件，并按事件循环驱动时钟（`ControlFlow::WaitUntil(next_deadline)`）
- [x] 焦点控件接受文本时调用 `set_ime_allowed`，并用 `set_ime_cursor_area` 上报光标矩形
- [x] `TerminalHost` 映射 crossterm 的 `Moved`/`Drag`/`Up`/滚轮，启用 bracketed paste 并映射为 `Ime::Commit`
- [x] `AppController::on_touch` 映射完整触摸生命周期，`on_text_input` 映射为 `Ime::Commit`
- [x] 离线测试：用 `handle_platform_event` 与 `AppController` 注入事件并断言；三目标交叉 clippy 通过
- [x] `TerminalHost` 与 `ironside-ui` 的桌面/终端模块不在 wasm 上编译；浏览器宿主不在本工单范围内（见工单 43）
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/platform/src/lib.rs`：`InputEvent` 新增 `Ime(PlatformImeEvent)`、`FileDrop(PlatformFileDrop)`，`PointerKind` 新增 `Entered`/`Left`。
- `crates/render-terminal/src/host/{mod.rs,tty.rs}`：按 500 行红线拆分 `host` 子模块；映射 `Moved`/`Drag`/`Up`/`ScrollUp`/`ScrollDown`/`Paste` 及扩展按键，启用/恢复 `EnableBracketedPaste` 并将粘贴映射为 `ImeEventKind::Commit`。
- `crates/ui/src/application/mod.rs`、`crates/ui/src/desktop_host/{mod.rs,winit_host.rs}`、`crates/ui/src/app_controller/input.rs`：完整转发指针生命周期、滚轮、IME、文件拖放，桌面循环按 `next_deadline` 切换 `ControlFlow::WaitUntil` 并同步 `set_ime_allowed`/`set_ime_cursor_area`；`AppController::on_touch` 映射 `PointerType::Touch` 全生命周期，`on_text_input` 派发 `ImeEventKind::Commit`。
- 新增离线测试 `crates/ui/tests/host_input_mapping.rs`。
