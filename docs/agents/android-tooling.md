# Android Skills、CLI 与 MCP 工具链适配清单

本文档是 Ironside 在 Android 平台使用第三方 Coding Agent Skills、CLI 工具与 MCP 服务调试/验证本项目的唯一真源（与 [xcode-tooling.md](./xcode-tooling.md) 对等）。

核心前提与约束（详见根目录 `FEATURE_MATRIX.md` 与 `platform-shells/android/README.md`）：

- Android 宿主（`platform-shells/android/`）是原生 Kotlin + Gradle 多模块工程（`:app` APK + `:ironside-shell` AAR），通过 JNI（`jni/ironside_jni.c` + 生成的 `ironside_control_jni_gen.c`）与 Rust 核心交互；纯 `ANativeWindow` + wgpu 渲染，**零 WebView / 零 DOM**、无 Compose UI 层；
- `FEATURE_MATRIX.md` 当前状态为 **Scaffold（Experimental；2026-12-29 已在 HONOR 90 GT / MagicOS 10 真机完成 Todo Demo 与 Daypulse 全链路验证——Today/Recap/My shelf/10k 历史筛选与搜索/`+` 记录 sheet 与软键盘 IME/Log session/HOME 恢复/旋转/冷启动，以及首屏渲染、触摸、默认启动等；晋升门禁尚未全部满足）**：上游 b7daf2f 已将 6 类 `.native()` 控件（`IronsideNativeIslandHost.kt`）、8 域 `IronsideOsCapabilities.kt` 与 Debug-only `IronsidePreviewHost.kt`/`IronsidePreviewClient.kt` 接入 `IronsideActivity`（仍需真机逐项签收 TalkBack / 原生控件 / QR 预览），且未内置 `gradlew`；
- 因此本阶段 Android 相关 Skills 的首要用途是**补全真机/模拟器验收与调试链路**（Vulkan/GLES 帧、触摸、IME、TalkBack、`.native()` 控件），而非扩展新功能。

---

## 1. 当前立即可用：官方 `android/skills`（Google）

来源：<https://github.com/android/skills>（11.2K★）。通过 `npx skills add android/skills -l` 查看全部，安装单个用 `npx skills add android/skills -s <skill>`。

| Skill | 本项目落点与验收项 | 前提 / 备注 |
| :--- | :--- | :--- |
| **`android-cli`** | Google `android` CLI 统一入口：`sdk`、`emulator`、`build`、`run --apks=<apk> --device=<serial>`（区分 `-` 与 `=` 语法）、`install --apks` 增量安装、`layout`（JSON UI/无障碍树）、`screen capture [--annotate]`、`screen resolve --string="input tap #N"`、`input tap/text/swipe/key/scroll`、`device hub`、`profiler`、`signals`。在项目无 `gradlew` 时可直接 `android build`/`android run` 构建安装调试包；配合 `screen capture --annotate` + `screen resolve` 做 1:1 触摸命中与 TalkBack 语义树验证。 | 需安装 Google `android` CLI（Windows 有官方安装脚本）。这是 **CLI，不是 MCP**。Compose 预览能力对本项目不适用。 |
| **`android-profiler`** | 系统 trace（`perfetto`）、Java heap dump、native heap profile、CPU callstack sample、自定义 trace 配置；覆盖首帧/渲染掉帧/启动耗时/内存排查。 | 需 USB 调试与包名；环境脚本见 skill 内 `references/env_setup.md`（用 `$SKILL_ROOT` 引用，勿硬编码路径）。 |
| **`perfetto-trace-analysis`** | 用 PerfettoSQL（`trace_processor`）分析 CPU/Graphics/IO/Memory/Power，如 `android.startup.startups` 查启动；与 `android-profiler` 配套。 | 要求产出 `<trace>_analysis.md` scratchpad 记录分析过程。 |
| **`anr-audit-and-fix`** | 静态审计主线程阻塞（Kotlin/Java）+ ANR trace 报告诊断；用于 `IronsideActivity` 主线程与 JNI 回调排查。 | 面向 Java/Kotlin 源码，适合 `platform-shells/android/`。 |
| **`testing-setup`** | 为现有 Android 测试配置（`libs.versions.toml`、build 文件）补齐 local/device 测试基座；后续补 Android instrumentation 测试前先跑它。 | 需可编辑 Gradle 文件。 |
| **`r8-analyzer`** | R8/ProGuard 配置分析与 AGP 9.3+ standalone analysis 任务；定位 release 混淆后的类/栈映射。 | 需 AGP 9.3+ 或可用 R8 配置。 |
| **`android-jni-security`** | JNI 安全审计：跨线程 `JNIEnv` 获取、local/global ref 生命周期、pending exception、缓冲区越界、TOCTOU；直接覆盖 `jni/ironside_jni.c`、`ironside_control_jni_gen.c` 与 `IronsideActivity.kt` 跨线程回调（`GlobalRef`/`surfaceDestroyed` 等）。 | 直接可用，安全类 skill（646 安装）。 |

---

## 2. 设备交互与 UI 调试（CLI / MCP）

| Skill / 工具 | 能力摘要 | 安装 / 前提 |
| :--- | :--- | :--- |
| **`callstack/agent-device@agent-device`**<br>+ `@android-emulator` | 快照即引用：`agent-device open <app>` → `@eN`，`press`/`click`/`fill`/`longpress --settle`、`scroll`、`back`、`snapshot -i`、`screenshot`、`wait text\|stable`、`install/reinstall/uninstall`、`device status/release --stale`。Android/Android TV/Fire TV/iOS/tvOS/macOS/HarmonyOS。适合自动驱动真机/模拟器完成触摸、按键、输入回归。 | `npm install -g agent-device@latest`（或 `npx skills add callstack/agent-device@agent-device -g -y`）。Windows 暂未验证。 |
| **`openai/plugins@android-emulator-qa`** | `./gradlew :<module>:install<BuildVariant>`、启动 Activity、tap/swipe/text/keyevent、`uiautomator dump`、screencap、`logcat --pid`/`-b crash`/`-d`；自带 scripts 封装。 | 依赖 gradle wrapper；本项目无 `gradlew` 时改用 `android run --apks` 或 `adb install`。 |
| **`mobile-next/mobile-mcp@mobile-automation`** | MCP 工具面：`mobile_list_available_devices`、`mobile_list_elements_on_screen`、`mobile_take_screenshot`、`mobile_click_on_screen_at_coordinates`、`mobile_swipe_on_screen`、`mobile_type_keys`、`mobile_press_button`、`mobile_launch_app`、`mobile_terminate_app`、`mobile_list_apps`、`mobile_open_url`、`mobile_start/stop_screen_recording`、`mobile_list_crashes`、`mobile_get_crash`、`mobile_get_screen_size`。 | MCP 服务需在 Agent 客户端挂载。 |
| **`mobile-next/mobilecli@mobilecli`** | CLI：`devices`、`screenshot`、实时流、`io tap/doubletap`（坐标或 `@eN`）、`snapshot`、`dump ui --format json\|text`（含 rect）、`device boot`、app install/uninstall/launch/terminate/clear data、file push/pull、crash reports、log 查看。 | `npm install -g mobilecli@latest`。WebView 相关命令不适用（本项目零 WebView）。 |
| **`tiagodanin/android-debug-bridge-mcp@adb-mcp`** | MCP 服务 `android-debug-bridge-mcp` + CLI `adb-agent`：按 text/content-desc/resource-id 点击（带遮挡感知），`adb-agent flow 'open <pkg> > tap "X" > type "..." > wait "Home"'`，归一化 0–1 坐标；tap/double/long/swipe/scroll、ASCII input、keys、screenshot/record/rotate/unlock；logcat、deeplink、broadcast、push/pull、settings、emulator finger/send。 | 安装量极小（2），使用前需审查源码。 |
| **`web-infra-dev/midscene-skills@android-device-automation`** | 基于截图的视觉 LLM 定位（`@midscene/android`）：act tap/double/long/input/scroll/drag/zoom/keys/Back/Home。 | 需视觉模型 API key；约 1 分钟/命令且非确定性，仅用于探索性验证，不进 CI。 |
| **`takahirom/android-cli-ui-automation-skill@android-cli-ui-automation-skill`** | `android` CLI + adb 工作流：launch → `android layout`/`screen capture --annotate` → `adb shell input` → re-observe；`screen resolve --string="input tap #N"`；`dumpsys window`。 | 与 `android-cli` 同源思路，可当工作流模板参考。 |
| **`bitwarden/android@interacting-with-android-device`** | `android-device` MCP 服务 6 工具：capture、find_element（遮挡检测）、tap_at、tap_element、navigate、input_text。 | bitwarden 内部仓，可用性未确认。 |
| **`juancf/scrcpy-mcp@android-automation`** | scrcpy 驱动的 MCP：start_session/tap/swipe/long_press/drag_drop/scroll/ui_dump/ui_find_element/input_text/clipboard_set/get/rotate_device/notifications/settings/MJPEG video stream/stop_session。 | 需 scrcpy；无 install app/logcat 能力。 |

---

## 3. 日志、性能与测试加固

| Skill | 能力摘要 / 本项目落点 | 备注 |
| :--- | :--- | :--- |
| **`openai/plugins@android-performance`** | simpleperf 采样（native/Kotlin/Java/framework）、Perfetto、`gfxinfo framestats`、`dumpsys meminfo`、`am dumpheap` + shark-cli、heapprofd；附 `scripts/simpleperf_hotspots.sh`、`scripts/heapprofd_reports.sh`。 | `simpleperf --app` 需 debuggable/profileable；脚本为 bash（Git Bash/WSL）。 |
| **`skydoves/android-testing-skills@extracting-logs-with-logcat`** | logcat stream vs dump、buffer 选择、filter、`-v json`、PID/时间、文件轮转、R8 丢弃 `Log.d` 的坑。 | 对应 `adb logcat` 原生排障。 |
| **`skydoves/android-testing-skills@scripting-adb-for-ci`** | CI 退出码/重试/超时、多设备 `-s serial`、`adb forward/reverse`、`am instrument` 恒返回 0 需读 `INSTRUMENTATION_STATUS_CODE`。 | 后续 Android CI 真机门禁基础。 |
| **`skydoves/android-testing-skills@running-instrumented-tests-via-adb`** | `adb shell am instrument -w`、分片、Orchestrator。 | 后续 instrumentation 测试。 |
| **`rcosteira79/android-skills@android-debugging`** | 调试清单、`adb shell ls /data/anr` + pull、`adb bugreport`、Perfetto、R8 栈还原。 | 社区 skill（199★）。 |
| **`httprunner/skills@android-adb`** | adb 速查：`-s serial`、`wm size`、ADB Keyboard 中文输入、stderr 处理、ADB server 故障。 | 仓库仅 2★，先审后用。 |
| **`hyperb1iss/hyperdroid-skill@android`** | 设备连接、无线调试、`adb devices -l` 诊断。 | 通用设备连接。 |

---

## 4. Rust NDK / JNI 构建与崩溃符号化

| Skill | 能力摘要 / 本项目落点 | 备注 |
| :--- | :--- | :--- |
| **`po4yka/rust-skills@rust-android-build`** | Rust `cdylib` + NDK linker、`.cargo/config.toml` 按 ABI 配 rustflags、16 KiB page alignment、Gradle `jniLibs` 接线、native debug symbols、导出符号白名单、release smoke、AAR/Prefab。 | 对应 `bash platform-shells/scripts/build-android.sh --device --debug --flagship`（Rust features `bitmap,mobile-bridge,flagship,todo-app`）的 Android 构建链。 |
| **`aeondave/malskill@android-jni-ndk`** | Kotlin/Java ↔ native 桥接、JNI/NDK 配置、`System.loadLibrary`/`RegisterNatives`/`@FastNative`、JNI refs & exceptions、16 KiB page、cargo-ndk + jni-rs、Rust panic 跨 JNI、`ndk-stack`/`llvm-addr2line` 还原 tombstone。 | 安全向仓库（53★、30 安装），先审后用。 |
| **`dotnet/skills@android-tombstone-symbolication`** | 仅 .NET for Android 的 tombstone 符号化。 | **不适用**（本项目无 .NET Android 宿主）。 |

---

## 5. 暂不采用 / 明确不适用

- **`limrun-inc/skills@limrun-android-emulator` / `@limrun-gradle`**：云 Android 方案，明确声明不使用本地 emulator/SDK，需 Limrun 账号与 API key（仓库仅 3★、Snyk Fail）。本项目晋升门禁要求**本地 Android NDK + Emulator/真机** E2E，暂不采用。
- **`software-mansion/argent@argent-android-emulator-setup`**：面向 Argent 工具链的本地 SDK/AVD 管理，Snyk Fail，不采用。
- **Compose / React Native / Flutter / Capacitor / Expo / Tauri 类 Skills**：本项目零 WebView、无 Compose UI；仅 `android` CLI 的 `android create`（默认 Compose）不能被项目直接使用，`preview` 能力亦不适用。
- **`callstackincubator/appduct@appduct`**：需应用内注册，非通用调试工具。
- **`finalscave/ndktraceskills@android-native-crash-analysis`**：安装量 2、4★、无许可证，仅作参考。

---

## 6. 工具面分工（Android 调试 CLI / MCP 与 Ironside CLI / MCP）

| 工具面 | 入口 | 职责范围 |
| :--- | :--- | :--- |
| **Google Android CLI** | `android`（官方 android/skills） | `sdk`/`emulator`/`create`/`build`/`describe`/`analyze`/`run --apks`/`install --apks`/`layout`/`screen`/`input`/`device hub`/`profiler`/`signals`。 |
| **设备驱动 CLI / MCP** | `agent-device`、`mobilecli`、`mobile-mcp`、`android-debug-bridge-mcp`、`android-device` MCP | 跨设备快照、按 `@eN`/语义节点/坐标点击、输入、截图、崩溃与日志；避免手写坐标 tap。 |
| **ADB / Logcat / Perfetto / Simpleperf** | `adb`、`adb-agent`、`perfetto`、`simpleperf`、`trace_processor` | 底层设备控制、日志、系统 trace 与 CPU/内存剖析。 |
| **Gradle / NDK 构建** | `platform-shells/scripts/build-android.sh`、`check-mobile-env.sh --skip-cargo`、`cargo ndk`、`android build` | 构建 `:app`/`:ironside-shell`、生成并校验 JNI C 产物（58 符号对齐）、Android 字体/资源打包。 |
| **Ironside CLI / MCP** | `is` / `is mcp`（见 `skills/ironside-cli`、`skills/ironside-protocol`） | 离线三态诊断（`is doctor --target android` 输出 `buildable`/`packageable`/`device_ready`）、真机/模拟器运行编排（`is run --target android` 驱动 `build-android.sh`）、JSON Schema 导出与校验、`.ironside-trace` / Perfetto 回放，以及在线附着 Debug Mode 暴露 14 个 `ironside_*` MCP 工具（含 3 个嵌入式硬件工具）。 |

---

## 7. 安装方式与本环境记录

- 仓库自有 skill 真源是 `skills/`（`.agents/skills` 与 `.claude/skills` 是指向 `../skills` 的指针文件）。第三方 skill 建议通过 `npx skills add ...` 安装到项目或全局（`-g` 全局、`-p` 项目），**不要覆盖项目自有 skill**。
- 常用命令：

```bash
npx skills add android/skills -l                    # 列出官方 Android skills
npx skills add android/skills -s android-cli        # 安装单个官方 skill
npx skills add callstack/agent-device@agent-device -g -y
npm install -g mobilecli@latest
```

- 记录（2026-12-29）：当前环境 GitHub 克隆失败（`[SKILLS_GIT_CLONE_FAILED]`，`curl 28 Recv failure: Connection was reset`），**本次未安装任何第三方 skill**；`npx skills add` 不支持 `--dry-run`（`[SKILLS_UNKNOWN_OPTION]`）。网络恢复或手动 clone 后，按上表登记并安装实际用到的 skill。
- 真机实证记录（2026-12-29，HONOR 90 GT `MAG-AN00` / MagicOS 10 / Android 16，adb 已授权）：`build-android.sh --device --debug` 构建、`adb install -r -t` 安装后，`am start -W -n ai.yundu.ironside.demo/ai.yundu.ironside.IronsideActivity` 冷启动成功（进程存活、前台 Activity 正确、无 `FATAL EXCEPTION`/`UnsatisfiedLinkError`/ANR），Todo 首屏完整渲染；点击输入框弹出系统软键盘，软键盘输入并提交后待办计数 1→2，筛选“全部 All”与 `[删]` 删除测试项均生效。实机踩坑：Android 默认特性必须含 `todo-app`（否则回退 `VoidComponent` 首屏纯黑）；CMake 导入 `libironside_ui.so` 必须设置 `IMPORTED_NO_SONAME TRUE`（否则 `DT_NEEDED` 写入绝对路径并在真机报 `UnsatisfiedLinkError`）；Honor 安装确认页失焦会被记为 `User rejected permissions`，需避免并行 adb/`am start` 操作；`adb shell input text` 不经过自定义 `InputConnection`，需点击软键盘按键；Windows 上 Honor ADB 接口需在设备实例 `Device Parameters` 追加 Google USB GUID `{f72fe0d4-...}` 才能被 adb 枚举。详见 `platform-shells/android/README.md` 的“真机验证记录”。
- 真机进展（2026-12-29 晚，合并 b7daf2f 后，最终包 23:24:27 / 63,055,659 B / SHA256 `F9DAA157…`）：`IronsideDemoActivity` 无 extra 冷启动默认进入 **Daypulse Today**（COLD 693ms、无系统标题栏、`Recap ↗` 箭头已显示、`45m` 单行、`AI CO-PILOT`/`Live Action Log` 卡片与 iOS 截图对齐）；`recap ↗` 空白根因是 `NotoColorEmoji.ttf` 被 cosmic-text 优先赋给 U+2197 且 Swash 栅格化为 1×0 空蒙版，已在 `mobile_fonts/android.rs` 排除 Emoji 位图字体并加 `HnEmoji.ttf` 排除单测（`mobile_fonts` 3 passed）。真机已验：Today 滚动/Recap 周报页（`WEEKLY INSIGHT`、`Time by hobby (Ranked)`）、My shelf、10k 历史（`Activity log · 10001 items`、分类筛选、搜索框软键盘输入/退格 `Archive · 1 matched`）、`+` 记录 sheet（软键盘输入标题、返回键收键盘保留 sheet、`Log session` 后周汇总 8h35m→9h20m、Today 3h logged）、HOME 恢复、横竖屏旋转（manifest `configChanges`，不重建 Activity）、系统浅/深色切换（`cmd uimode night no/yes` 应用即时换肤）、无障碍树（Today 20 节点、`+` sheet 16 节点含原生代理与虚拟节点重复）。**已知限制**：Daypulse 当前为纯内存态（force-stop 冷启动回到种子数据；源码无持久化实现，iOS 同源）；无障碍仅暴露关键控件，hero 数字/会话行非独立节点，完整读屏/TalkBack 需人工签收（设备未启用读屏）；底部 dock Android 为 Rust 文字胶囊 vs iOS 原生玻璃 tab bar+QR；Honor 系统 FPS 浮层遮挡 header 属系统叠加。Kotlin 源码移回 `ironside-shell/src/main/java/ai/yundu/ironside/` 解决 Gradle 8.9 隐式依赖，`IronsideNativeIslandHost`/`IronsideOsCapabilities`/`IronsidePreviewHost` 的 Kotlin 编译错误已修；本地单测：`xtask package::mobile` 2 passed、`render-gpu::text::mobile_fonts` 3 passed、`ui::flagship` 4 passed；rustfmt（2024）与行数红线检查通过。

---

## 8. 推荐落地顺序

1. **先打通本地基座**：`check-mobile-env.sh --skip-cargo` → `platform-shells/scripts/build-android.sh` → 连接模拟器/真机确认 `adb devices -l`；
2. **接入 `android-cli` + `mobilecli`/`agent-device`** 完成首轮真机/模拟器验收（Vulkan/GLES 帧、1:1 触摸、IME、TalkBack 语义树、`.native()` 控件）；
3. **性能剖析**：`android-profiler` + `perfetto-trace-analysis` + `openai/plugins@android-performance` 做首帧/掉帧/启动/内存排查；
4. **JNI 安全与构建加固**：`android-jni-security`、`rust-android-build`、`android-jni-ndk` 审计 `jni/ironside_jni.c`、`ironside_control_jni_gen.c` 与跨线程回调，配合 `ndk-stack` 还原 tombstone；
5. **测试与 CI**：`testing-setup` + `android-testing-skills` 系列补齐 instrumentation 测试与 Android CI 门禁。
