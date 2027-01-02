# 04: **Terminal Renderer** 零冗余双缓冲、字素簇一致测宽与 `VectorGraphic` 字符降级

**What to build:** 消除 **Terminal Renderer** 的高频堆拷贝开销与显示缺口：改为双 **CellBuffer** 原地交换/复写并采用精细 SGR 关闭码，避免空差分帧整表堆克隆；统一国旗 Regional Indicator、VS16 宽化与 ZWJ 组合 Emoji 的字素簇分段与布局测宽；为 `VectorGraphic` 提供确定性字符降级绘制，并消费容器级 `opacity`/变换元数据，确保终端下 `Checkbox` 勾选态与图表清晰可读。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 帧提交改为前后双 **CellBuffer** 原地交换或 `clone_from` 复用容量，空差分帧零整表克隆与零冗余输出分配，并使用精细 SGR 属性关闭码减少转义体积
- [x] 统一 **CellBuffer**、ANSI 差分步进、左边缘裁剪与 `TerminalTextMeasurer` 的字素簇分段与显示宽度计算（正确处理国旗 Regional Indicator 对、VS16 宽化与 ZWJ 序列）
- [x] **Terminal Renderer** 消费 `VectorGraphic` 节点并输出确定性字符降级（覆盖 `Checkbox` 勾选态与 `BarChart`/`LineChart`/`Sparkline` 图表），不再静默渲染为空白
- [x] 终端渲染消费场景稀疏 `opacity`（低透明度降级为 dim/隐藏）与平移变换元数据，并修复 Inline 模式下视口上方鼠标坐标错误映射为第 0 行的越界问题
- [x] 通过 `CellBuffer` 与 ANSI 差分集成测试验证上述全部契约，且满足单文件 ≤ 500 行与 WASM/全目标 `clippy` 门禁
