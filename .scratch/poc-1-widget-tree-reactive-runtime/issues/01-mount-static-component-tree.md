# 01: 挂载静态嵌套 Component 并读取 Widget Tree

**What to build:** 框架使用者可以实现新的 Component trait（构建方法 + 可选挂载/卸载钩子），在构建结果中嵌入子 Component，交给 Runtime 挂载，然后读取完整的 Widget Tree 快照、按 WidgetId 查询节点。每个 Widget 都有 Runtime 分配的唯一 WidgetId，首次进入 Widget Tree 时调用挂载钩子。这是第一条端到端路径，也是 POC-1 唯一测试 seam（Runtime 公开 API）上的第一个集成测试。

预重构：ironside-component 目前依赖 ironside-widget，而 WidgetNode 需要持有子 Component，会形成循环依赖，需先调整 crate 依赖方向（例如把 trait 与 WidgetNode 放到同一 crate，或反转依赖）。旧的 `Properties / Message / view / update` 设计及 `ironside-ui` 门面中的 `with_component`、`NoMessage`、`NoProperties` 随之调整。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] Component trait 为"构建方法 + 默认空实现的挂载/卸载钩子"，不再要求 `Send + Sync`，可作为 trait 对象存放
- [x] 构建方法接收 Runtime 提供的构建上下文，至少能获取当前 WidgetId
- [x] WidgetNode 新增"子 Component"变体（可带 key）；不新增 Column/Row/Fragment/Conditional
- [x] WidgetId 由 Runtime 分配，Component 不需要自己造 Id
- [x] Runtime 能挂载根 Component，递归实例化所有子 Component，产出 Widget Tree
- [x] 能读取 Widget Tree 快照，并按 WidgetId 查询节点
- [x] 每个 Widget 首次挂载时调用一次挂载钩子
- [x] crate 依赖无环，`ironside-ui` 门面与新 API 一致，workspace 编译通过且无警告
- [x] Runtime seam 上的集成测试覆盖：单个 Component、多层嵌套 Component、WidgetId 唯一性、挂载钩子调用

## Comments

- 已在提交 `f71a553` 完成；本次改动 crate 均为 0 警告，4 个未改动历史骨架 crate 的 5 条既有警告已记录于 `.scratch/poc-1-widget-tree-reactive-runtime/report.md` 第四节。
