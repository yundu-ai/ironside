# 04: 共享 Todo List 组件、终端可交互示例与 POC-6 验收收尾

**What to build:** 编写一份完全平台无关、供桌面 GPU 与移动端复用的共享 Todo List **Component** 模块，并在门面 crate 提供可在 macOS / Linux / Win11 终端真实运行的交互式 Todo List 示例，补齐无 TTY 端到端集成测试与 ADR-005 / ADR-008 POC-6 验收报告。

**Blocked by:** `03: Runtime 最小焦点管理与 crossterm 终端宿主（键鼠与 Resize）`

**Status:** done

- [x] 编写平台无关的共享 Todo List **Component** 模块（仅依赖组件、响应式与样式层，零终端或平台依赖，确保 POC-3 桌面 GPU 示例可直接复用）：
  - 支持输入新待办（键盘字符输入 + 退格 + `Enter` 或点击「添加」提交）；
  - 支持点击待办项勾选/取消完成状态；
  - 支持点击删除按钮移除待办项（待办列表使用带 `key` 的子组件保持身份）；
  - 支持按 `All` / `Active` / `Done` 筛选并展示剩余未完成计数；
  - 支持中文待办内容与高对比状态配色
- [x] 在门面 crate 新增可运行的终端交互式 `todo-list` 示例（含操作提示，按 `Esc` 或 `Ctrl+C` 干净退出恢复终端）
- [x] 在无 TTY 集成测试中端到端模拟完整用户操作序列（输入英文与中文待办 → 回车添加 → 点击勾选完成 → 切换 Active/Done 筛选 → 点击删除 → 终端 Resize），通过 **CellBuffer** 断言每一步渲染文本、布局对齐与颜色状态
- [x] 产出 POC-6 验收报告，对照 ADR-005 能力矩阵与 ADR-008 POC-6 验证项逐项给出结论并记录任何差异
- [x] 全量 CI 门禁通过：格式检查、全 workspace `clippy -D warnings`、全量 `--locked` 测试与打包干跑
- [x] 更新 POC-6 的 `spec.md` 与 `01..04` 全部工单状态为 `done`

## Comments

- 已交付零平台依赖共享组件 `ironside_ui::todo_app::TodoApp`、终端交互示例 `cargo run -p ironside-ui --example todo-list --locked`、端到端离线测试 `todo_list_terminal.rs` 与验收报告 `.scratch/poc-6-terminal-renderer/report.md`。
