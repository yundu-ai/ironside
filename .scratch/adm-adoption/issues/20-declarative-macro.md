# 20: 声明式过程宏

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 在 `ironside-widget-macros` 实现声明式界面宏，展开为 `WidgetNode` 与控件构造函数的链式调用。

**Blocked by:** 07, 19

**Status:** ready-for-agent

- [ ] 元素、属性、子节点、`if`/`for`、事件回调、语义标注语法
- [ ] 展开结果只引用 `::ironside_widget` 路径；报错指向用户代码位置
- [ ] trybuild 或等价的编译失败用例（若需新增 dev-dependency 先确认）
- [ ] 离线测试：宏写法与手写链式调用产生相同的 **Widget Tree**
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
