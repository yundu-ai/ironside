# 20: 声明式过程宏

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 在 `ironside-widget-macros` 实现声明式界面宏，展开为 `WidgetNode` 与控件构造函数的链式调用。

**Blocked by:** 07, 19

**Status:** done

- [x] 元素、属性、子节点、`if`/`for`、事件回调、语义标注语法
- [x] 展开结果只引用 `::ironside_widget` 路径；报错指向用户代码位置
- [x] 编译失败用例（通过 `ironside_widget` 内置 `compile_fail` doctest 实现，无需引入额外 dev-dependency）
- [x] 离线测试：宏写法与手写链式调用产生相同的 **Widget Tree**
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/widget-macros/src/{lib.rs,parse.rs,codegen.rs}`：实现 `ui!` 过程宏，支持 `container`/`text`/`empty`/`placeholder`/`component`/`keyed_component`/`(expr)`、`style:`/`semantics:`/`on_event(ctx):`/`focusable(ctx):` 以及 `if`/`else`/`for` 子节点流控；展开仅引用 `::ironside_widget` 路径，语法错误精准指向用户 token span。
- `crates/widget/src/lib.rs`：重导出 `ui`、`WidgetNode`、`WidgetSemantics` 并附带 2 条 `compile_fail` doctest 校验未知元素与未知属性诊断。
- 新增离线等价测试 `crates/widget/tests/declarative_macro.rs`，断言 `ui!` 与手写链式调用生成完全相同的 `WidgetTree`、`SemanticTree` 与事件行为。
