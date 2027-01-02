# 02: `ironside-reactivity` 无毛刺响应式图与零拷贝 `with`/`update`

**What to build:** 在保持 `ironside-reactivity` 第 1 层默认零外部依赖与 `!Send` UI 线程模型不变的前提下，将其升级为完整的无毛刺（Glitch-Free）响应式图：为 **Signal** 新增零拷贝借用读取 `with`、原地修改 `update` 与等值短路 `set_if_changed`，落地 **Scope**、**Memo**、**Effect**、`batch()`、`untrack()` 与两阶段拓扑调度（push-dirty/pull-validate）；同步迁移 `TextInput` 与 `CodeEditor` 使用 `with`/`update` 访问 `TextEditor`，消除高频交互中整份撤销栈深拷贝。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] **Signal** 与 **ReadSignal**/**WriteSignal** 支持零拷贝 `with(|v| ...)`、原地 `update(|v| ...)`、等值短路 `set_if_changed`（当 `T: PartialEq`），并保持既有 `get`/`set` 向后兼容
- [x] 新增 **Scope**（释放时自动清理名下全部订阅、**Memo** 与 **Effect**）、**Memo**（等值截断缓存计算）、**Effect**（自动重追踪与清理回调）、`batch()` 事务与公开 `untrack()`
- [x] 菱形依赖图（`A -> B`, `A -> C`, `(B, C) -> D`）在更新 `A` 时保证无毛刺（`D` 永不读到新旧混合态）且仅求值一次
- [x] `TextInput` 与 `CodeEditor` 对 `TextEditor` 信号的高频读取与编辑迁至 `with`/`update`，不再在按键、拖拽与重建时深拷贝整份撤销栈
- [x] 关闭 `debug` feature 时 `ironside-reactivity` 保持零外部与零内部依赖，开启 `debug` 时正常上报调试事件
- [x] 通过公开 API 单元测试、属性测试与零克隆计数测试，且满足单文件 ≤ 500 行与 WASM/全目标 `clippy` 门禁
