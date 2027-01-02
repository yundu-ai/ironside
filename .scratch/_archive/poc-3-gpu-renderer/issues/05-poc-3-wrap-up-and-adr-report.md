# 05: POC-3 验收收尾与 ADR 对照报告

**What to build:** 汇总 POC-3 无头离屏像素测试与桌面窗口实测结果，逐项对照 `ADR-004` 与 `ADR-008` POC-3 验证项产出验收报告（显式记录对 `ADR-008` 窗口归属措辞的澄清），跑通全量 CI 门禁并更新全部工单与规格状态为 `done`。

**Blocked by:** `04: 桌面 WinitHost 窗口、按需重绘与共享 Todo List 桌面闭环`

**Status:** done

- [x] 产出 POC-3 验收报告，逐项对照 `ADR-008` POC-3 与 `ADR-004` 给出验收结论
- [x] 在报告中显式记录窗口与 **Surface** 归属 **Platform Host**（澄清 `ADR-008` 旧措辞）以及 `Image` / `Path` 延后说明，不静默改写原 ADR
- [x] 如实记录本机 macOS 桌面窗口实测结果与 CI 无头环境验证边界（如无硬件 GPU 时的软件适配或跳过说明）
- [x] 全量 CI 门禁通过：格式检查、全 workspace `clippy -D warnings`、全量 `--locked` 测试与打包干跑
- [x] 更新 POC-3 的 `spec.md` 与 `01..05` 全部工单状态为 `done`

## Comments

- 完整验收结论与 ADR 对照已记录于 `.scratch/poc-3-gpu-renderer/report.md`（全仓 179 passed，clippy `-D warnings` 0 警告）。
