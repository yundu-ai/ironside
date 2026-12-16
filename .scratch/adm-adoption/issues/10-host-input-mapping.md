# 10: 宿主输入映射：winit、crossterm 与 AppController

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 把三个宿主的原始输入完整映射到新事件模型，并接入时钟与 IME。

**Blocked by:** 08, 09

**Status:** ready-for-agent

- [ ] `ironside-platform` 的 `InputEvent` 增加 `Ime`、`FileDrop`、`PointerEntered`/`PointerLeft`，转发 `Up`/`Move`/滚轮
- [ ] `WinitHost`/`Application` 转发全部指针、滚轮、IME、文件拖放事件，并按事件循环驱动时钟（`ControlFlow::WaitUntil(next_deadline)`）
- [ ] 焦点控件接受文本时调用 `set_ime_allowed`，并用 `set_ime_cursor_area` 上报光标矩形
- [ ] `TerminalHost` 映射 crossterm 的 `Moved`/`Drag`/`Up`/滚轮，启用 bracketed paste 并映射为 `Ime::Commit`
- [ ] `AppController::on_touch` 映射完整触摸生命周期，`on_text_input` 映射为 `Ime::Commit`
- [ ] 离线测试：用 `handle_platform_event` 与 `AppController` 注入事件并断言；三目标交叉 clippy 通过
- [ ] `TerminalHost` 与 `ironside-ui` 的桌面/终端模块不在 wasm 上编译（若工单 41 尚未完成，由本工单保证不引入新的 wasm 编译错误）；浏览器宿主不在本工单范围内（见工单 43）
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
