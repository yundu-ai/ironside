# 09: 鸿蒙参考组同机基准（Kuikly + Flutter-OHOS）

**What to build:** 在固定设备与等价负载下补齐鸿蒙参考组对照：除既有 Flutter/Slint 条件外，加入 Kuikly 与 Flutter-OHOS 作为鸿蒙同机参考，采集启动与连续滚动样本并归档原始轨迹；条件不满足或样本不足时只报单项结果，不阻断平台交付。

**Blocked by:** 06（鸿蒙真机交互与证据签收）；沿用既有 `.scratch/native-release-validation` 的指标工具与对照协议。

**Status:** ready-for-agent

关联 ADR-0048 决策 6⑤，遵循 ADR-0047 的同机对比条件、样本量与报告边界。

- [ ] 固定设备、数据、字体、视口、刷新率、构建优化、缓存条件与温度范围，轮换运行顺序，采集 Ironside 与 Kuikly、Flutter-OHOS 的等价启动与滚动负载样本，保留原始轨迹与异常轮次。
- [ ] 每方可比配置至少 10 次独立进程启动、滚动累计至少 1,000 个呈现帧；报告启动逐次值与中位数、滚动分布与超期占比、峰值内存与安装体积。
- [ ] 缺样本或条件不一致只报单项，不发布排名；结论与既有 Flutter/Slint 对照分开归档，且不阻断平台交付。

## Comments

- 2026-12-30 阻塞：Ticket 06 的物理 API 26 设备与系统读屏签收尚未完成；当前模拟器（API 24，127.0.0.1:5555）未安装 Kuikly 或 Flutter-OHOS 参考应用，工作区也没有对应可用的参考包/构建链；因此本轮未采集任何对照样本，按 ADR-0047 不得发布排名或推断结论。待物理设备与两个参考应用可用后，按固定设备/数据/字体/视口/刷新率/构建模式条件执行并归档原始轨迹。
- 2026-12-31 预检/准备完成，仍无可采集样本（三项均待验）：已固化可复用协议 `scripts/native_validation/HARMONYOS_BENCH.md`（固定 `nova16-A` 设备别名、`daypulse-history-10k-v1` 等价 10k 变高列表、HarmonyOS Sans SC、1152x2520、120Hz、20-25C、release、`fixed-1` 缓存；冷/热各 >=10 次独立启动、滚动 >=1,000 个实际呈现帧、轮换顺序及 Ironside/Kuikly/Flutter-OHOS 构建/采集/归档步骤），预检证据见 `evidence/harmonyos-benchmark-preflight.md`；`python3 -B -m unittest discover -s scripts/native_validation` 14 项通过。阻塞事实：物理设备曾在尝试 `aa start` 时锁屏（`10106102`，需用户解锁），当前 `hdc list targets` 为 `[Empty]`；本机无 Kuikly/Flutter-OHOS 参考应用与 `flutter`/`dart`/`kotlinc` 工具链（仅有 DevEco `ohpm 6.1.2.285`/`hvigorw 6.24.4`/`hdc` 与 JDK 21；Kuikly ohosApp 需 Kotlin `2.4.21-KBA-001`/Gradle 8.13 产出 `libshared.so`，Flutter-OHOS `3.7.12-ohos-1.0.4` 需完整 SDK/Dart SDK/OHOS 引擎并配置等价列表与独立签名）。本轮未采集任何启动/滚动样本，未生成归一化轨迹，不发布排名；结论与既有 Flutter/Slint 对照分开归档。
- 2026-12-31 设备恢复后的复核：物理 nova 16 已稳定 USB 在线并解锁（保持亮屏），Ironside 可启动进入 `10k` History；试采 `hitrace`（`graphic/window/ace`, mono）在单次 300ms 上滑中记录 447 次 `HwcPresentDisplay` 实际呈现帧，采集链路可用。阻塞仍为 Kuikly/Flutter-OHOS 参考应用与 `flutter`/`dart`/`kotlinc` 工具链缺失；未完成三方冷/热各 >=10 次启动与 >=1,000 帧归档，未生成归一化轨迹/排名，三项保持待验。

## 待用户操作/选择（参考组与采集）

- **方案 A（三方对照，推荐）**：提供两个已签名 Release HAP（可放任意本地路径并告知路径，或放 `evidence/refs/`），附 bundle 名、版本/commit、构建命令；或在本机安装工具链与源码后告知路径，由代理实现等价列表并构建：
  - 等价负载必须遵循 `scripts/native_validation/HARMONYOS_BENCH.md`：`daypulse-history-10k-v1`（10,000 行、指定标题/副标题/时长、行高 84/58）、HarmonyOS Sans SC、1152×2520、120Hz、Release、`fixed-1` 缓存；普通 Demo 不算等价参考。
  - Kuikly：`Tencent-TDS/KuiklyUI` 的 `ohosApp` 改等价列表，Kotlin `2.4.21-KBA-001`、Gradle 8.13、JDK 17、`libshared.so` + `hvigorw assembleHap` + 独立签名。
  - Flutter-OHOS：`OpenHarmony-SIG/flutter_flutter` `3.7.12-ohos-1.0.4` 完整 SDK/Dart/OHOS 引擎，改等价列表后 `flutter build hap --release --target-platform ohos-arm64` + 独立签名。
  - 采集时保持真机 USB 在线、解锁亮屏；代理执行每方冷/热各 ≥10 次启动、滚动 ≥1,000 个实际呈现帧并归档原始/归一化轨迹。
- **方案 B（单项收口）**：不提供参考 HAP/工具链，则只采集 Ironside 单项基线，按“只报单项、不发布排名”归档，Ticket 09 以单项待验/不比较收口。
- 用户需告知选择 A 或 B；选 A 需提供参考 HAP 路径或工具链安装路径。
