# 08: 触摸与键盘提交

**What to build:** 让用户选择 Log session 或标题键盘“完成”录入活动，每次独立操作恰好新增一条记录。

**Blocked by:** 05、07

**Status:** ready-for-agent

关联 iOS 专项规格用户故事 4、5、6、11、12、14、15、16、17。遵循 ADR-0047、0049、0050。

- [ ] 沿用七端验收工单 04 的 Daypulse 共享场景 v1。两轮独立还原合成初态，本周 515 分钟，未筛选历史 10,000 条。通过真机公开界面操作，禁止直接派发 Action 代替系统输入。
- [ ] 触摸轮滚动 Today 后点加号，确认 Reading 和空标题，取消拼音 yue，输入“阅读📚”，切换字段设为 55 分钟。选中“阅读”，切后台 30 秒再恢复，检查草稿与选区，随后只点一次 Log session，期间不按标题键盘“完成”。
- [ ] 键盘轮先设 55 分钟，再输入同一标题并确认候选。候选确认不入库，只按一次标题键盘“完成”，不再点击面板按钮。
- [ ] 两轮分别核对本周 570 分钟、清除筛选后的 Activity log 10,001 条，新增项仅一条，标题恰为“阅读📚”、类别 Reading、时长 55 分钟。重新打开面板标题为空且无延迟回填。
- [ ] 复用 TestHarness 和 AppController，以 KernelApp 等价 Action 为无头参照，按 SemanticKey 比对稳定业务字段。预编辑泄漏与重复提交两个反例均须检出。排除临时节点号、日期、动画帧和 Revision 变化次数。
- [ ] 分别留存两轮真机操作与无头结果。无头参照通过不能补齐任一真机缺测。

## Comments

- 2026-12-31（无头参照已存在，真机两轮仍待验）：`crates/ui/src/flagship/tests.rs::daypulse_release_flow_matches_headless_actions` 已用 `TestHarness::mount_kernel_app(DaypulseKernelApp)` 生成 `KernelApp` 等价 Action 参照（570 分钟、10,001 条、`阅读📚` 单条），对比 `AppController` 真实触摸/原生控件路径；并显式以 `yue阅读📚`（预编辑泄漏）与重复提交两次为反例确认可检出差异。该无头结果不替代本工单要求的物理 iPhone 触摸轮、键盘“完成”轮与系统输入观测。
