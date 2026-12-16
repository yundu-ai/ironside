# 32: 过渡动画

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 基于运行时时钟实现样式过渡（悬停、展开收起、进度平滑）。

**Blocked by:** 09, 30

**Status:** ready-for-agent

- [ ] 颜色、尺寸、透明度插值与缓动
- [ ] 动画期间按 `next_deadline` 驱动重绘，结束后停止
- [ ] 离线测试：推进时钟断言中间帧
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
