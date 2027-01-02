# 05: 鸿蒙构建-签名-安装-运行收口进 is CLI

**What to build:** 把鸿蒙从环境检查、编译、签名、安装到启动的流程收口到统一 CLI，对齐 iOS 的 `is doctor/run --target ios` 体验：干净环境一条命令即可在连接设备上跑起来，USB 反向端口转发与退出清理不回归，底层脚本继续可独立使用。

**Blocked by:** None (can start immediately)

**Status:** done

**Completion:** resolved（doctor + 单测 + `is run` 端到端编签装启实跑）

关联 ADR-0048 决策 3。保留既有 `build-harmonyos.sh` 作为底层构建脚本，并保留 `is dev --usb` 的 `hdc rport` 反向端口转发与退出清理。

- [x] `is doctor --target harmonyos` 与 `is run --target harmonyos`（及对应打包/安装入口）在干净环境完成 SDK/设备检查、编译、签名、安装、启动一条命令闭环。
- [x] 缺少 DevEco/SDK/签名或设备不可达时给出可执行错误提示；`hdc rport` 反向转发与退出清理保持可用。
- [x] 底层构建脚本保留并被 CLI 调用，原有输出与构建产物无回归（同时修复 `build-harmonyos.sh --run` 的启动包名，从 `AppScope/app.json5` 读取而非写死 `ai.yundu.ironside.demo`）。

## 验证记录

- `cargo test -p ironside-cli --locked harmonyos -- --nocapture`：9 项通过，覆盖 probe/doctor/run-plan/签名/设备选择/`hdc rport` 清理。
- 实跑 `is --json doctor --target harmonyos`：`ok=true`，分阶段返回 build/package/device 就绪项（DevEco SDK、NDK、hvigorw、hdc、rust target、签名、设备 `127.0.0.1:5555 (TCP)` 全通过），`readiness_summary: buildable=true | packageable=true | device_ready=true`。
- 缺少工具/签名/设备的可执行提示由单元测试与 readiness 阶段字段覆盖；底层 `build-harmonyos.sh` 保留为构建步骤。
- 端到端实跑：解锁模拟器后执行 `is --json run --target harmonyos --release --device 127.0.0.1:5555`，3/3 步执行成功（`build-harmonyos.sh --hap --device --flagship --release` → `hdc install -r` → `hdc aa start`），返回 `{"ok":true,"exit_code":0}`，Daypulse 首屏渲染成功。首次因模拟器开发者模式锁屏报 `10106102`，解锁后重跑通过；同时补齐 CLI 计划漏传 `--flagship` 导致默认 Daypulse 未编入的问题。
