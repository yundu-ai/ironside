# 09: 运行时 Sans-I/O 时钟与双击判定

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 4 节为运行时增加由宿主驱动的时钟：宿主传入当前时间，运行时输出 `next_deadline`，并基于它实现 `click_count`。

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] 运行时 API：推进时间、查询 `next_deadline`，运行时内部不起线程、不读系统时间
- [ ] 组件可注册到期回调（供后续 Tooltip、光标闪烁、动画使用）
- [ ] 按时间和距离阈值计算 `click_count`
- [ ] 离线测试：手动推进时钟，断言双击判定与到期回调
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
