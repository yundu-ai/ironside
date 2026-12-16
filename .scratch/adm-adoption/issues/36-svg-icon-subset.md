# 36: SVG 导入：currentColor、线帽线连接、多边形与圆角矩形

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 让阶段 0 核对的 63 个 ADM 风格图标全部通过 `Strict` 导入。

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] `currentColor`：`VectorPrimitive` 颜色改为可表达「继承」的类型，绘制时取 **Widget** 的 `color`（破坏性变更，随 0.5.0）
- [ ] `stroke-linecap`/`stroke-linejoin`
- [ ] `polyline`、`polygon`、`ellipse`、`rect` 的 `rx`/`ry`
- [ ] 终端降级保持不变
- [ ] 离线测试：用虚构的等价图标样本断言导入结果与光栅化
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
