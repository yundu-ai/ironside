# Ticket 09 基准预检与当前阻塞（2026-12-31）

本文件记录 Ticket 09（Kuikly + Flutter-OHOS 鸿蒙同机参考组）本轮预检结果；固定条件与采集步骤见 `scripts/native_validation/HARMONYOS_BENCH.md`。

## 已完成

- 阅读 `AGENTS.md`、`CONTEXT.md`、Ticket 09、Ticket 16、ADR-0048、`scripts/native_validation/{README.md,METRICS.md,metrics.py,release.py}` 与现有测试；确认指标、归一化格式和“条件不一致只报单项、不发布排名”的边界。
- 新增 `scripts/native_validation/HARMONYOS_BENCH.md`，固化设备别名/数据/字体/视口/刷新率/温度/构建/缓存条件、等价 10k 变高列表负载、冷热各 >=10 次启动与 >=1,000 个实际呈现帧要求、轮换顺序、Ironside/Kuikly/Flutter-OHOS 构建采集步骤及归档口径。
- 参考组可行性调研（未形成可安装参考应用）：
  - Kuikly `Tencent-TDS/KuiklyUI` 鸿蒙壳 `ohosApp` 需 Kotlin `2.4.21-KBA-001`/Gradle 8.13 生成 `libshared.so`，再经 CMake 与 `hvigorw assembleHap` 组包；ohpm 可检索到 `@kuikly-open/render`（latest `2.34.0`），但本机系统 PATH 无 `kotlinc`/Gradle 鸿蒙构建链，且本机仅有 JDK 21（项目文档要求 JDK 17）；未完成构建。
  - Flutter-OHOS `OpenHarmony-SIG/flutter_flutter` `3.7.12-ohos-1.0.4` 需完整 SDK、Dart SDK 与 OHOS 引擎产物后才能 `flutter build hap --release --target-platform ohos-arm64`；同时需独立签名与等价列表工程。本机系统 PATH 无 `flutter`/`flutter-ohos`/`dart`，未形成可复位、可复现的已安装参考应用。
  - 本机可用的 DevEco 部件：`/Applications/DevEco-Studio.app/Contents` 下 `ohpm 6.1.2.285`、`hvigorw 6.24.4`、`hdc`、`devecocli 0.2.6`，SDK `default` 显示 API 24；网络探测 GitHub/Gitee/ohpm 当时可达。
- 运行 `python3 -B -m unittest discover -s scripts/native_validation`：14 项全部通过。

## 阻塞事实

- 物理设备 HUAWEI nova 16（`EMA-AL00U`，HarmonyOS `7.0.0.130`，API 26，序列号 `88Z9K26525025969`）已重新稳定通过 USB 连接（`hdc list targets` 可见），用户解锁后已设置 `power-shell timeout -o 3600000` 保持亮屏；Ironside 候选 app 可 `aa start` 并进入 `10k` History 列表。
- 已试采一段 `hitrace --trace_clock mono graphic window ace`：一次 300ms 上滑期间出现 447 次 `HwcPresentDisplay`（实际呈现帧），证明采集链路可用；但未形成 10 次冷/热启动与 >=1,000 帧的完整归一化轨迹，且 Kuikly / Flutter-OHOS 参考应用与工具链缺失，按 ADR-0047 仍不能做三方对照/排名。
- 当前系统仍无可用的 Kuikly 或 Flutter-OHOS 参考应用、无 `flutter`/`dart`/`kotlinc` 工具链；临时探测产物未保留在仓库或系统路径。
- 因 Kuikly / Flutter-OHOS 参考应用缺失（且 Ironside 启动/滚动全量采样尚未完成），本轮未生成三方归一化轨迹或排名；Ticket 09 三项保持未勾选/待验。

## 后续执行命令（设备复位后）

```sh
/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc list targets
# 需用户解锁物理设备后，确认前台与锁屏状态；再按 HARMONYOS_BENCH.md 构建/安装三方 HAP 并采集
/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc -t 88Z9K26525025969 shell aa start -a EntryAbility -b com.yonjay.ironside
python3 scripts/native_validation/metrics.py <normalized-trace.json>
python3 -B -m unittest discover -s scripts/native_validation
```
