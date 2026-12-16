# 25: semantic_surface 默认映射改用控件库

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 把 `semantic_surface/mapper.rs` 中按普通列表渲染的角色改为使用控件库，并为 `Dialog`/`Popover`/`Menu`/`Tooltip` 接入覆盖层。

**Blocked by:** 21, 22, 23, 24

**Status:** ready-for-agent

- [ ] `Select`、`Slider`、`Progress`、`TabList`、`Table`、`Tree`、`Grid` 等角色改用控件
- [ ] 浮层类角色包装为 `Overlay`
- [ ] 更新快照测试；`todo-agent` 等示例在 GPU 与终端下可用
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
