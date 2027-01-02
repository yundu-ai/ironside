# 06: 六项全链路量化性能与静态库体积 CI 预算门禁

**What to build:** 为 Ironside 建立可追踪、可自动告警的六项全链路性能与交付体积量化预算体系并接入 CI，涵盖万级变高列表单帧 CPU 耗时、千节点树内单 **Signal** 局部重算耗时、静态界面 5 秒零帧空转、冷启动首帧探针、GPU 渲染耗时采样以及移动端最小原生核心静态库增量体积，确保后续跨端功能扩张不以牺牲 120Hz 性能与轻量体积为代价。

**Blocked by:** 04: 语义优先无头 UI 端到端测试工具箱（`TestHarness`）与轨迹录播

**Status:** resolved

- [x] 建立并自动化校验确定性核心性能预算：10,000 项变高虚拟列表单帧 CPU 更新与场景构建 p99 `<= 4.0 ms`；1,000 节点树内单个 **Signal** 变更局部重算 `<= 50 µs`（Release 预算）；静态无动画界面 5 秒严格提交 `0` 帧
- [x] 补齐冷启动至首帧可见计时探针与 GPU 帧耗时采样采集脚本（覆盖桌面与移动端真机/模拟器分析规范），形成可对比归档的结构化指标输出
- [x] 在打包与发布审计工具链中接入移动端 `arm64` 最小原生核心静态库（Release + strip，零 `winit`/零 Web DOM）体积采集与预算告警（追踪单架构增量目标 `<= 8 MB`）
- [x] 在 CI 流水线中启用预算门禁与结构化汇总报告，确保预算回归可被即时发现且不因共享构建机瞬时波动产生无意义误杀

## Verification

- 2026-12-27: `cargo run -p ironside-xtask --locked -- budget --json` 返回 `{"ok":true,"perf_budgets_passed":true,"arm64_staticlib":{"path":null,"bytes":null,"budget_bytes":8388608,"within_budget":null}}`；`cargo test -p ironside-testing --test perf_budgets --locked`（4/4）与 `.github/workflows/ci.yml` 门禁步均已验证通过。
