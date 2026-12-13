# 05: POC-5 验收收尾与三端真机待验清单

**What to build:** 汇总无头 **AppController** 全生命周期测试、三端薄壳模板与 CI 交叉检查结果，对照 `ADR-008` POC-5 与 `ADR-0011` 产出验收报告，明确区分“已自动化验证项”与“待真机/SDK 环境实测项”，跑通全量 CI 门禁并结项。

**Blocked by:** `03: iOS C-FFI 桥接层与最小 Swift / UIKit 薄壳模板`、`04: Android（JNI）与 HarmonyOS（N-API / XComponent）薄壳模板与桥接适配`

**Status:** ready-for-agent

- [ ] 产出 POC-5 验收报告，逐项对照 `ADR-008` POC-5 与 `ADR-0011` 给出验收结论
- [ ] 在报告中透明列出“本机与 CI 已自动化验证项”与“待 Android NDK / Xcode / HarmonyOS DevEco 真机补充验收项”，不虚报真机运行结果
- [ ] 明确记录任何与 `ADR-008` 的偏差而不静默改写原 ADR
- [ ] 全量 CI 门禁通过：格式检查、全 workspace `clippy -D warnings`、全量 `--locked` 测试与打包干跑
- [ ] 更新 POC-5 的 `spec.md` 与 `01..05` 全部工单状态为 `done`
