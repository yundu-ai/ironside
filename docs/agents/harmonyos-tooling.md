# HarmonyOS Skills、CLI 与 MCP 工具链适配清单

本文档是 Ironside 在 HarmonyOS（OpenHarmony / ArkUI / DevEco）上接入本机 Coding Agent Skills、CLI 工具与 MCP 服务的唯一真源。与 Apple 平台对应文档见 `docs/agents/xcode-tooling.md`。

核心前提与约束（详见 ADR-0024、ADR-0028、ADR-0030、ADR-0041、ADR-0042、ADR-0043、ADR-0048）：

- HarmonyOS 宿主（`platform-shells/harmonyos/`）只保留最小必要 ArkTS / ArkUI 胶水（主嵌入路径按 ADR-0048 采用 ArkUI C-API `NodeContent` + `ContentSlot` 节点挂载，`XComponent` 保留为 API 12–18 回退与纹理通道，配合生命周期、IME、无障碍、`.native()` 原生控件与 Debug Live Preview）；UI 状态、布局与业务逻辑全部留在 Rust。
- 移动端与 Rust 核心经 Layer A 热路径 N-API + Layer B 生成式控制面绑定（`crates/ui/src/mobile_bridge/abi_schema.rs` → `ironside_control_napi_gen.c`，58 符号对齐）交互，生产包零 ArkWeb / WebView / DOM。
- 六类表单控件（`TextInput` / `NumberInput` / `TextArea` / `DatePicker` / `Select` / `Switch`）使用统一 `.native()` 路径，由 Rust 输出 `NativeControlDescriptor`，ArkUI 侧挂载真实平台原生组件；禁止按 `target_env = "ohos"` 退回 GPU 自绘文本框。
- 平台能力以真机实证为准；当前基线设备 HUAWEI nova 16（`EMA-AL00U`，OpenHarmony 7.0.0.130，API 26，`arm64-v8a`，`88Z9K26525025969`），已于 2026-12-31 完成物理真机渲染、触控/滚动、中文九键拼音 IME、系统屏幕朗读与后台恢复签收，`FEATURE_MATRIX.md` 中 HarmonyOS 状态为 `Verified`（Tier 2）。

---

## 1. HarmonyOS Skills（DevEco Code / `devecocli skills`）

| Skill | 本项目落点与使用时机 | 前提 / 备注 |
| :--- | :--- | :--- |
| **`deveco-cli`** | HarmonyOS 任务的默认路由 skill：覆盖 `devecocli` 的 `create` / `build` / `check arkts` / `run`（含 `--apply`、`--hotreload`）/ `device` / `emulator` / `ui` / `log` / `docs` / `skills` / `signature` / `serve mcp`。工作区含 `build-profile.json5` 或 `oh-package.json5`，或任务涉及鸿蒙文档/构建/部署/日志/UI 时优先加载。 | DevEco Code 已内置 Router-aware 版本；不要用 `devecocli init --skill` 覆盖。 |
| **`hmos-arkui-develop-skill`** | 单次会话**首次书写 `.ets` 前必读**：ArkTS 致命陷阱、状态管理 V1/V2 约束、组件属性 / 事件参数速查、`@Observed` + `@ObjectLink`、`ForEach` key 与 `build()` 结构规则。直接保护 `platform-shells/harmonyos/**/*.ets`（以及脚手架生成的 `harmonyos/` 目录）。 | 无外部依赖；先查表再写组件。 |
| **`hmos-arkts-knowledge-retriever`** | 纯 ArkTS（非 UI）语法与 API 细节有疑问时检索本地仓库级权威资料，替代凭记忆作答。 | 与 `devecocli docs search` 互补：前者查语言/API 约束，后者查本地鸿蒙开发文档。 |
| **`hmos-arkts-syntax-checker`** | ArkTS 编译报错、`hvigorw` 构建失败时的静态语法检查与修复闭环（含 HAP 产物定位）。 | 实际执行仍优先 `devecocli check arkts` + `devecocli build`。 |
| **`hmos-arkts-deprecated-interface-checker`** | 清理 SDK 废弃接口、升级 API 版本时使用（当前 ArkTS 编译警告中 `vp2px` / `getContext` 提示即属此类，迁移前先小范围验证）。 | 无外部依赖。 |
| **`hmos-runtime-fix-skill`** | 构建通过但运行期 JSCrash / 闪退 / 白屏 / ArkTS 未捕获异常 / hilog 诊断入口；先取日志再读代码。 | 通过 `devecocli device` / `devecocli log` 取证。 |
| **`hmos-dfx-analyzer`** + **`hmos-jscrash-analysis`** / **`hmos-cppcrash-analysis`** | 收到 FaultLog 目录或 AppFreeze / CppCrash / JSCrash 堆栈时做确定性分诊与根因报告；`dfx` subagent 自动加载。 | 编译错误、普通 HiLog、性能/内存问题不走此路径。 |
| **`hmos-design-to-arkts`** | Pixso / Figma / MasterGo 设计稿或 DSL 转 ArkUI 任务。 | **先完成 MCP 依赖检查**：Figma 需 Anchor MCP（`figma_to_code_*` + `FIGMA_ACCESS_TOKEN`）；Pixso 需客户端 MCP 或 `https://pixso.cn/mcp`；MasterGo 按 Magic → Vibe → 社区插件顺序验证。依赖缺失时只给安装指引，不代装。 |
| **`hmos-arkui-statemgt-migration`** | ArkUI 状态管理 V1 → V2 迁移；与 Ironside 原生控件宿主从 `@Prop` 迁至 `@Observed` / `@ObjectLink` 的演进方向一致。 | 仅迁移任务加载。 |
| **`hmos-multidevice-*`**（`scenario-entry` / `screen-window-size`） | 折叠屏、分屏、多窗口、断点与响应式布局适配；涉及安全区 / 避让区时按场景路由。 | 仅多设备适配任务加载。 |
| **`hmos-memory-anti-regression`** | 同应用两版本内存 topdown 对比与 ArkTS Heap / Native Heap / SO 劣化归因（`hiprofiler` / `htrace` / `hidumper`）。 | 性能/内存专项，非常规开发。 |
| **`hmos-connect-api-cli-skill`** | 华为开发者中心（AGC）建应用、证书/Profile 签发、上架与正式签名等发布流程。 | 仅发布/签名任务；本地调试签名优先 `devecocli signature generate`。 |

项目的通用框架/CLI/MCP 约束仍由 `skills/ironside`、`skills/ironside-cli`、`skills/ironside-hardware`、`skills/ironside-protocol` 提供；本文只补充 HarmonyOS 平台面。查看/安装机器上的 HarmonyOS skills：`devecocli skills list -l` / `devecocli skills find <keyword>` / `devecocli skills add --skill <name>`。

---

## 2. HarmonyOS CLI

| 工具面 | 命令 / 入口 | 职责范围 |
| :--- | :--- | :--- |
| **DevEco CLI** | `devecocli build`、`devecocli check arkts [files...] --project <path>`、`devecocli check lint`、`devecocli run [--skip-build] [--apply <file>] [--hotreload]`、`devecocli device list/view`、`devecocli ui screenshot/layout/click/swipe/text`、`devecocli log --crash/--from/--tail`、`devecocli docs search/read/catalog`、`devecocli skills`、`devecocli signature generate` | DevEco Code 内默认 HarmonyOS 工具链（包装 `hvigorw` / `ohpm` / `hdc` / emulator）。编辑 `.ets` 后先跑一次 `devecocli check arkts`，再 `devecocli build` 或 `devecocli run`。`ui layout` 只返回屏幕可见节点；多设备时用 `--device <name\|serial>` 或 `-t`。 |
| **HarmonyOS SDK 原生工具** | `hdc list targets` / `hdc -t <serial> shell ...`、`hvigorw assembleHap\|assembleHar`、`ohpm`、`snapshot_display`、`uitest dumpLayout\|uiInput` | 底层取证与手动部署。macOS 默认 SDK 在 `/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/{native,toolchains}`；直接调用 `hvigorw` 前导出 `DEVECO_SDK_HOME` 与 `OHOS_NDK_HOME`。`hdc` 多目标时（USB 真机 + `127.0.0.1:5555` 模拟器）必须显式 `-t`。 |
| **Ironside 鸿蒙构建脚本** | `bash platform-shells/scripts/build-harmonyos.sh [--hap\|--har\|--all] [--debug\|--release] [--sim\|--device] [--flagship] [--skip-hvigor] [--install] [--run]` | 交叉编译 `ironside-ui`（`aarch64-unknown-linux-ohos` / 模拟器 `x86_64-unknown-linux-ohos`，零 winit / 零 Web DOM 审计），产物 `platform-shells/harmonyos/libs/<arch>/libironside_ui.so`，再由 hvigor 组包。Daypulse 示例需 `--flagship`。`--install` / `--run` 自动选 USB 真机并 `hdc install -r` + `aa start`。 |
| **Ironside 移动环境门禁** | `bash platform-shells/scripts/check-mobile-env.sh [--skip-cargo]` | C11 `-Wall -Wextra -Werror` 编译+链接校验 N-API/JNI 胶水、符号/调用点漂移、模板完整性、500 行红线等。 |
| **Ironside CLI (`is`)** | `is --json doctor --target harmonyos`、`is --json run --target harmonyos [--release] [--dry-run]`、`is --json dev --target harmonyos [--qr --usb]`、`is --json package --target harmonyos [--dry-run]`、`is new <name> --template six-platform` | `run` 驱动 `build-harmonyos.sh`；`package` 调 `ironside-xtask package harmonyos-har` 并执行六端切片/零残留审计；`six-platform` 脚手架生成 `src/platform/harmonyos.rs`、`harmonyos/` ArkUI HAR 消费工程（`@ironside/shell` → `file:../vendor/ironside.har`，含 `stage-shell-har.sh`/`build-hap.sh`）及 `package_harmonyos: is package --target harmonyos` 提示；`is apps list/observe/actions/invoke/rpc` 与 `is mcp` 面向 Debug Mode / Live Preview 通用工具面。 |
| **USB 反向转发** | `is dev --qr --usb`（或手动 `hdc -t <serial> rport tcp:<port> tcp:<port>`） | `--usb` 为每个在线 `hdc` 目标建立 `rport` 隧道并在退出时自动清理；iOS 用 `iproxy`、Android 用 `adb reverse`。`is` 的 USB 状态回报包含 `harmony_targets`。 |

常用排查步骤：构建前 `devecocli check arkts` → `devecocli build`；装到真机后 `devecocli ui screenshot` / `hdc -t <serial> shell uitest dumpLayout -p /data/local/tmp/layout.json` 验证真实 ArkUI 组件树（例如 `.native()` 应显示为 `TextArea` / `TextInput` / `Select` / `Toggle`，而非仅 `XComponent`）；运行期日志 `devecocli log --crash --bundle-name <bundle>` 或 `devecocli log --level E --from 5m --tail 200`。

---

## 3. HarmonyOS MCP

| MCP 服务 | 入口 / 配置 | 职责与边界 |
| :--- | :--- | :--- |
| **`deveco-mcp`** | `devecocli init --mcp [--project <path>] [--agent <a,b>]` 写入 Agent 配置；由 `devecocli serve mcp` 以 stdio 提供（环境变量 `PROJECT_PATH`、`DEVECO_PATH`、`NODE_MAX_OLD_SPACE_SIZE`、`DEBUG=1`） | 提供 `.ets` 与 C/C++ 语法检查工具（`check`），与 `devecocli check arkts` / ArkTS 编译门禁互补。全局 MCP（无 `--project`）仅支持 `opencode` / `cursor`，其余 Agent 必须项目级配置。不要用 `init --skill` 覆盖 DevEco Code 自带的路由 skill。 |
| **Ironside MCP `2026-07-28`** | `is mcp`（默认 stdio）或 `is mcp --transport http --bind 127.0.0.1:7788` | 暴露 14 个 `ironside_*` 工具：6 个离线（`ironside_doctor`、`ironside_list_schemas`、`ironside_get_schema`、`ironside_validate_schema`、`ironside_list_semantic_families`、`ironside_summarize_trace`）、5 个在线附着/回放（`ironside_list_apps`、`ironside_observe_tree`、`ironside_list_actions`、`ironside_invoke_action`、`ironside_replay_action_log`）与 3 个嵌入式硬件工具。工具面平台无关；HarmonyOS 真机经 `is dev --qr --usb` 的 `hdc rport` 隧道接入，Debug 预览宿主位于 `platform-shells/harmonyos/entry/src/debug/ets/IronsidePreviewHost.ets`（仅 `#if DEBUG` / debug 源码集，生产包零残留，由 `xtask audit` 守卫）。 |
| **`hmos-design-to-arkts` 设计源 MCP** | Pixso MCP（`pixso-mcp_*` 工具；本地客户端 ≥2.2.0 开启 MCP 或远程 `https://pixso.cn/mcp` + 鉴权）/ Figma Anchor MCP（`figma_to_code_*` 工具 + `FIGMA_ACCESS_TOKEN`）/ MasterGo（官方 Magic MCP → Vibe → 社区插件） | 仅在把设计稿转换为 ArkTS 时使用；`hmos-design-to-arkts` 会先检查会话工具列表是否存在对应能力工具。依赖不满足时必须停止并给安装指引，不得自行安装或伪造工具结果。 |

---

## 4. Ironside HarmonyOS 宿主实现红线（近期真机踩坑沉淀）

1. **原生控件必须是真原生组件**：`.native()` 控件在 ArkUI 侧始终挂载 `TextInput` / `TextArea` / `DatePicker` / `Select` / `Toggle`，不要在 HarmonyOS 上改用 GPU 自绘文本框或仅编辑时透明代理；`@Observed` 模型 + `@ObjectLink` 原地更新 + 稳定 `ForEach` key，外层按裁剪交集定位（`clipX/Y/Width/Height`），`hitTestBehavior(HitTestMode.Default)` 让多行文本域内部滚动归属自身。
2. **XComponent 触摸路由**：`XComponent` 配置 `libraryname` 时 ArkTS `.onTouch` 不会触发，触摸只走 C-API `DispatchTouchEvent`。在 XComponent 之上放置全屏 `Text('')` 触摸层（`id('ironside_surface')`、`hitTestBehavior(HitTestMode.Block)`、`focusOnTouch(true)`）承接页面手势并转调 `onTouchAt` / `onMultiTouch`；原生控件浮层位于其上方。**禁止**给控件外层设置 `HitTestMode.Transparent`，否则拖拽 TextArea 会穿透到 XComponent 导致底层 GPU 页面同步滚动/卡顿。
3. **VSync 合帧**：使用 `@ohos.graphics.displaySync` 的 `DisplaySync` 把内核唤醒、触摸脏帧与原生控件事件合并到下一个 VSync；`pendingFrameRender` 置位后在帧回调中统一执行 `syncNativeControlsFromEngine` → `syncAndRender()` → 二次同步 + 软键盘/IME/无障碍桥接。不要在每次触摸/按键回调里同步全量渲染。
4. **失焦收键盘**：原生输入 `onFocus` 时把 `TextInputController.stopEditing()` / `TextAreaController.stopEditing()` 注册为 `IronsideNativeIslandHost.endInput`；点击画布触摸层时 `onGpuSurfaceTouch()` 释放焦点并 `requestFocus('ironside_surface')` 收起软键盘。
5. **构建/运行注意**：`hvigorw` 依赖 `DEVECO_SDK_HOME` + `OHOS_NDK_HOME`；`libironside_napi.so` 链接时必须带 `-Wl,-soname,libironside_ui.so` 且 `DT_NEEDED` 不得含宿主机绝对路径（见 `build-harmonyos.sh`）；开发者模式下设备锁屏会导致 `aa start` 报 `Error Code:10106102`，需先解锁；`devecocli ui layout` 仅含屏幕内节点，验证屏外控件可先滚动或查看完整 dump。
6. **验收证据**：真机 UI 走查同时记录 `uitest dumpLayout` 的原生组件类型（`TextArea` / `TextInput` / `Select` / `Toggle` 计数）与拖拽前后控件 bounds 不变（证明未联动底层 GPU 滚动），并做亮/暗模式截图与 `hdc` 日志检查。
