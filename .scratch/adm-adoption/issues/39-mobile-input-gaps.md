# 39: 移动端：触摸手势、惯性滚动、安全区域、软键盘与组字

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 补齐缺口 14（优先级最低）。

**Blocked by:** 10, 13

**Status:** ready-for-agent

- [ ] 触摸拖动滚动与惯性（基于时钟）
- [ ] 安全区域与软键盘高度 inset API，焦点输入框自动避让
- [ ] 软键盘显隐跟随焦点；iOS/Android/鸿蒙壳支持组字文本
- [ ] `AppController` 契约测试；真机验证项在报告中标记待验
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
