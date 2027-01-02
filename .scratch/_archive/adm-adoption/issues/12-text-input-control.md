# 12: 可编辑文本控件（单行、多行、密码）

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 在 `ironside-widget::controls` 实现可编辑文本控件，并替换 `semantic_surface` 中的 `SemanticTextInput`。

**Blocked by:** 07, 08, 10, 11

**Status:** done

- [x] 光标与选区（基于 `ironside-core::text` 的编辑状态），按字素簇/UTF-8 字符安全移动
- [x] 键盘导航：方向键、Home/End、按词移动、Shift 扩展选区、Delete/Backspace
- [x] 快捷键：全选、复制、剪切、粘贴（经 `Clipboard`）、撤销/重做
- [x] IME：组字文本带下划线显示、提交，上报光标矩形（由宿主 `DesktopApp::ime_cursor_area` 上报）
- [x] 多行模式（换行、上下移动）与密码模式（掩码显示、禁止复制）
- [x] 终端降级可用；`SemanticRole::TextInput`/`TextArea` 适配
- [x] 离线测试：注入事件序列断言文本、光标、选区与 **RenderScene**
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/text.rs`：扩展 `TextEditor`，新增 UTF-8 安全的光标/选区/按词/按行/多行上下移动、前后删除、撤销/重做栈、IME `preedit`/`commit_ime` 与密码掩码显示。
- `crates/widget/src/controls/text_input.rs`：实现独立可复用 `TextInput` 与 `TextInputMode::{SingleLine, MultiLine, Password}`，接入 `Keymap`、`Clipboard`、`ImeEvent`（组字下划线绘制）及 `SemanticRole::TextInput`/`TextArea` 标注；`SemanticTextInput` 同步支持 `Ime::Commit`。
- 新增离线测试 `crates/widget/tests/text_input_control.rs`。
