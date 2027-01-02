# 09: 声明式人体工学升级（**Style** Builder、布局原语、内联事件与实用化 `ui!` 宏）

**What to build:** 显著降低使用 Ironside 编写真实界面的代码样板与认知负担：为 **Style** 补齐覆盖高频属性的零开销链式 Builder；在 `ironside-widget` 提供一等 `row`/`col`/`stack`/`spacer` 布局组合原语与内联容器事件挂接能力（不再被迫为每个可点击区块手写独立 `Component` 结构体）；重构 `ui!` 过程宏使其与链式 API 等价并修复子节点事件绑定作用域陷阱，在官方核心示例中实际采用验证。

**Blocked by:** 01 (`01-runtime-dirty-flags-and-event-loop`)

**Status:** resolved

- [x] **Style** 提供覆盖尺寸、间距、Flex/Grid 布局、背景/文字色、圆角、边框、阴影、透明度、溢出、字号/字重/对齐与状态样式的零开销链式 Builder 方法
- [x] `ironside-widget` 暴露一等布局组合原语（`row`、`col`、`stack`、`spacer`）与内联节点事件挂接辅助，支持直接为容器节点绑定点击/键盘/焦点等交互回调
- [x] 重构 `ui!` 过程宏：支持链式样式属性、一等控件构造与修复子节点 `on_event`/`focusable` 绑定到目标子节点（而非错误绑定到外层组件句柄）
- [x] 将至少一个核心官方示例（如 `hello-world` 与 `todo_app` 或桌面示例）迁移采用新流式 Builder / 布局原语 / `ui!` 宏，消除大段重复样式样板并通过全部示例编译与既有功能测试
- [x] 覆盖新 Builder、内联事件与 `ui!` 宏作用域语义的集成测试全部通过，满足单文件 ≤ 500 行与 `clippy` 门禁
