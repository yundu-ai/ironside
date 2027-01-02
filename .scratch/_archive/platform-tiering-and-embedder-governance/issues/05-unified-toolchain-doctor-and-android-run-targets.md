# 05: 工具链诊断单一真源化与 Android 真机/模拟器运行路径

**What to build:** 让 `is doctor` 针对桌面、iOS、Android、HarmonyOS 与 ESP32 给出真实可信的环境诊断，明确拆分可编译、可打包与有可部署设备三项状态，并让 Android 运行命令支持选择模拟器或物理 ARM64 真机。

**Blocked by:** None (can start immediately)

**Status:** done

关联规格用户故事 28、29、30，遵循 ADR-0049 与 ADR-0054。

- [x] 重构 `is doctor --target <desktop|ios|android|harmonyos|esp32>`，与各平台真实构建脚本共享依赖探测规则，在 JSON 与人类可读输出中分别明确报告可编译、可打包与有可部署设备三项就绪状态及精确缺失项。
- [x] 补齐 Android 诊断对 Android NDK、Android SDK、`adb` 与 Gradle Wrapper 的真实探测；在刻意清空或缺少这些工具的隔离环境运行 `is --json doctor --target android` 时，必须返回 `ready: false` 并指明具体缺失项。
- [x] 解除 `is run --target android` 固定传入模拟器的限制，支持按参数与设备发现结果区分模拟器与物理 ARM64 真机部署路径，并在缺少设备或签名配置时明确指出受影响的阶段。
- [x] 通过 `ironside-cli` 黑盒集成测试覆盖全部五个目标在工具齐备与缺项环境下的诊断输出和退出码契约。

## Comments

- 2026-12-30 已完成实施与复验：`is doctor` 已按 `buildable`/`packageable`/`device_ready` 三态输出，Android 缺 NDK/SDK/Gradle/adb 精确报错 `ready: false`，`is run --target android` 支持物理 ARM64 真机与模拟器选择，通过 `doctor_and_android_run` 黑盒测试。
