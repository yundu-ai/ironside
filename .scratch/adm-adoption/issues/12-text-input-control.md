# 12: 可编辑文本控件（单行、多行、密码）

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 在 `ironside-widget::controls` 实现可编辑文本控件，并替换 `semantic_surface` 中的 `SemanticTextInput`。

**Blocked by:** 07, 08, 10, 11

**Status:** ready-for-agent

- [ ] 光标与选区（基于 `ironside-core::text` 的编辑状态），按字素簇移动
- [ ] 键盘导航：方向键、Home/End、按词移动、Shift 扩展选区、Delete/Backspace
- [ ] 快捷键：全选、复制、剪切、粘贴（经 `Clipboard`）、撤销/重做
- [ ] IME：组字文本带下划线显示、提交，上报光标矩形
- [ ] 多行模式（换行、上下移动）与密码模式（掩码显示、禁止复制）
- [ ] 终端降级可用；`SemanticRole::TextInput`/`TextArea` 适配
- [ ] 离线测试：注入事件序列断言文本、光标、选区与 **RenderScene**
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
