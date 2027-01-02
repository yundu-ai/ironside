# Ironside Android 薄壳模板

本目录提供遵循 ADR-0011 与阶段 3B **Agent Kernel** 协同契约的 Android Kotlin 薄壳，将 `SurfaceView`（`ANativeWindow`）、`MotionEvent`、IME 文本输入、前后台回调和原生能力/控件转发至 Rust 核心。

## JNI 跨线程回调与零 UAF 边界规范

1. **非阻塞唤醒（防死锁红线）**：JNI 层调用 `ironside_app_set_redraw_callback` 时，后台回调运行在 `ironside-agent-kernel` 工作线程。回调体只能通过 `JavaVM::AttachCurrentThread`（或原生 `ALooper_wake`）异步通知 `IronsideActivity.onKernelRedrawRequested()`（内部使用 `Handler(Looper.getMainLooper()).post` 切主线程），严禁同步等待 UI 线程或在回调体内重入任何 `ironside_app_*` FFI。
2. **`GlobalRef` 生命周期与 `release_fn`**：JNI 层为 `IronsideActivity` 创建 `NewGlobalRef`（或弱全局引用 `NewWeakGlobalRef`）并装入 `user_data` 结构体，配套传入 `release_fn` 在其中调用 `DeleteGlobalRef`。Rust 保证先丢弃 `KernelSubscription` 确保全部在途回调退出后，再精确调用一次 `release_fn`。
3. **后台租约释放**：`surfaceDestroyed` 调用 `nativeOnBackground`（委托 `ironside_app_on_background`），即时清焦点、释放人类 **EditLease** 并回收 GPU **Surface**，同时保持 `KernelHandle` 活跃。
4. **触摸与审批映射**：JNI 层通过 `ironside_ui::mobile_bridge::map_android_motion_action` 转换 `MotionEvent.actionMasked`，并在读取 `ironside_app_pending_approvals_json` 后立即调用 `ironside_string_free` 释放 C 字符串。

## 构建说明（需 Android SDK + NDK + `cargo-ndk` + JDK/Gradle）

```bash
rustup target add aarch64-linux-android
# 在 Git Bash/WSL 中运行（Windows 用 Git Bash；JAVA_HOME/ANDROID_HOME/ANDROID_NDK_HOME 用 POSIX 路径）
bash platform-shells/scripts/build-android.sh --device --debug --flagship
```

- 产物：`platform-shells/android/app/build/outputs/apk/debug/app-debug.apk`（包名 `ai.yundu.ironside.demo`，launcher 为 `ai.yundu.ironside.demo.IronsideDemoActivity`）。
- `--flagship` 必填：`ANDROID_FEATURES` 默认 `bitmap,mobile-bridge,flagship,todo-app`（可用 `IRONSIDE_ANDROID_FEATURES` 覆盖）；不带 `--flagship` 时仅编译 `bitmap,mobile-bridge`，APK 不含 Daypulse/Todo 业务应用，Daypulse 入口会落到空壳。
- `IronsideDemoActivity` 继承 `ai.yundu.ironside.IronsideActivity`，默认 `registeredAppName() = "daypulse"`（桌面无 extra 启动即 **Daypulse Today**）；可用 `adb shell am start -W -n ai.yundu.ironside.demo/.IronsideDemoActivity --es ai.yundu.ironside.REGISTERED_APP_NAME daypulse` 显式指定。`IronsideActivity.onCreate` 在 `super.onCreate` 前调用 `requestWindowFeature(Window.FEATURE_NO_TITLE)` 移除系统标题栏。
- `IronsideActivity` 在未注册业务 app 工厂时回退 `ironside_app_create_todo_kernel()`；缺少 `todo-app` 会挂载 `VoidComponent`（`WidgetNode::Empty`），表现为进程存活但首屏纯黑。
- Android Kotlin 源码位于 `ironside-shell/src/main/java/ai/yundu/ironside/`（`IronsideActivity.kt`、`IronsideAccessibilityProvider.kt`、`IronsideNativeIslandHost.kt`、`IronsideOsCapabilities.kt` 与 `generated/`）。`ironside-shell/build.gradle.kts` 只用 `java.srcDirs("src/main/java")`：不要把父目录 `..` 作为 Kotlin 源根，否则 `:app/build/` 会被当作输入，Gradle 8.9 报 `:ironside-shell:compileDebugKotlin uses output of task ':app:...' without declaring an explicit or implicit dependency` 而构建失败。`crates/xtask/src/package/mobile/android.rs`、`platform-shells/scripts/check-mobile-env.sh` 与 `build-android.sh` 的路径/ABI 参数须与此布局保持一致（`-Pironside.android.abis=...`）。
- 上游 b7daf2f 新增的 `IronsideNativeIslandHost.kt`（6 类 `.native()` 控件）、`IronsideOsCapabilities.kt`（8 域能力）与 Debug-only `app/src/debug/.../IronsidePreviewHost.kt`/`IronsidePreviewClient.kt` 已接入 `IronsideActivity`；本地修复了其 Kotlin 编译错误（`return@setOnCheckedChangeListener`、`when` 表达式函数改块体、`nativeExportNativeControlsJson` 名称）。
- 字体回退：`crates/render/gpu/src/text/mobile_fonts/android.rs` 加载 `Roboto`、`NotoSansCJK`（`fonts.xml`）与 `NotoSansSymbols-Regular-Subsetted.ttf` / `NotoSansSymbols-Regular-Subsetted2.ttf` 探针及 `Symbols` 额外扫描（覆盖 `☾`、`☀` 等主题符号）；**不加载 `NotoColorEmoji.ttf` / `HnEmoji.ttf` 等 Emoji 位图字体**——cosmic-text 0.17 会优先把 `↗`(U+2197) 等 emoji-capable 符号分配给它们，而 Honor 的 Emoji 位图字体经 Swash 栅格化得到 1×0 空蒙版（只留 17.43px 排版宽度），导致 Recap 胶囊空白；排除后 `↗` 正常回退到 `Noto Sans CJK JP` glyph 801，`◆`/`→` 亦正常。`mobile_fonts/tests.rs` 含 `HnEmoji.ttf` 被排除断言。

> 链接注意：Rust `cdylib` 默认不带 `SONAME`，CMake 导入目标必须设置 `IMPORTED_NO_SONAME TRUE`，否则 `libironside_jni.so` 的 `DT_NEEDED` 会写入构建机绝对路径，真机加载报 `UnsatisfiedLinkError: dlopen failed ... not found`。`ironside-shell/src/main/cpp/CMakeLists.txt`、`jni/CMakeLists.txt` 与 `crates/xtask/src/package/mobile/android.rs` 的暂存模板保持一致。

## 真机验证记录（2026-12-29）

- 设备：HONOR 90 GT（`MAG-AN00`），MagicOS 10 / Android 16；SDK platform-tools 37.0.3、build-tools 35.0.0、NDK 26.3.11579264 / 27.0.12077973、JDK 21（`D:\DevelopmentTools\jdks\jdk-21.0.12.1`）、Gradle 8.9；Windows 用 `D:\DevelopmentTools\Git\bin\bash.exe` 运行构建脚本并设置 POSIX 路径的 `JAVA_HOME`。
- 安装：`adb install -r -t app-debug.apk` 后 Honor 依次弹出安全审核确认页（点 **继续**）与指纹/密码验证（`com.hihonor.coauthservice/.UnifiedAuthenticationDialogActivity`），必须由机主在手机上确认；期间若有其他会话操作手机导致安装页失焦，会被记为 `INSTALL_FAILED_ABORTED: User rejected permissions`。
- **Daypulse（2026-12-29 22:57 预合并构建，已验证）**：默认 launcher `IronsideDemoActivity` 无 extra 冷启动直接进入 **Daypulse Today**（`● daypulse` 黄色汇总卡 `8h 35m` / `4/4 awards` / `107% of 8h`、Daily log 14→20 日期环、3 条 Today 会话、底部 `Today / + / My shelf / 10k` 胶囊栏）；无系统标题栏，`45m` 单行显示（已修 `dur.shrink(0.0)`），进程存活且 logcat 无 `FATAL EXCEPTION`/`UnsatisfiedLinkError`/ANR。该构建 `Recap ↗` 的箭头与主题 `☾/☀` 缺失（字体发现未加载 Symbols 字体），已在本地补字体回退并编入新包。
- **Todo Demo（早前构建）**：`am start -W -n ai.yundu.ironside.demo/ai.yundu.ironside.IronsideActivity` 冷启动成功，Todo 首屏完整渲染；点击输入框弹系统软键盘，软键盘输入并提交后待办 1→2、输入框清空并新增条目；筛选“全部 All”与 `[删]` 删除测试项生效。`adb shell input text` 属硬件键注入，不经过 `IronsideInputConnection`，自动化输入需点击系统软键盘按键。
- **b7daf2f 合并后最终构建（2026-12-29 23:24:27）**：APK 63,055,659 B，SHA256 `F9DAA157CBA16479…`；`libironside_ui.so` 含 `AI CO-PILOT` / `Live Action Log`（上游 `crates/ui/src/flagship/view/insights.rs` 接入 Today）与 `NotoSansSymbols` 探针且已排除 Emoji 位图字体。23:24:43 安装成功；无 extra 冷启动 `am start -W -n ai.yundu.ironside.demo/.IronsideDemoActivity` → `LaunchState: COLD` 693ms、进程存活、logcat 无 `FATAL EXCEPTION`/`UnsatisfiedLinkError`/ANR，首屏即 **Daypulse Today**（无系统标题栏、`Recap ↗` 箭头恢复、`45m` 单行、`AI CO-PILOT`/`Live Action Log` 卡片可见）。
- **Daypulse 全链路真机验收（2026-12-29 23:15–23:28，`MAG-AN00`）**：
  - Today 滚动后 `AI CO-PILOT`/`Live Action Log` 实时更新（`Human 7 · rev#7`、`[HUMAN] switch_tab r6→r7 applied` 等）；点 `Recap ↗` 进入周报页：`WEEKLY INSIGHT · Movies 3h 10m rev #8`、目标 8h、`Time by hobby (Ranked)` 排名（Movies/Photos/Gaming/Reading/Music）与 `Live Action Log 8 ops`。
  - 底部 dock：`My shelf`（VOL.01 Movies 2 sessions 3h10m、轮播圆点/前后箭头、In this collection）；`10k`（`Activity log · 10001 items (window 0..11)`、滚动列表）；搜索框聚焦弹软键盘、退格清空、软键盘输入 `cat` → `Archive · 1 matched (window 0..1)`；点分类 chip 后搜索框同步显示分类名（`Reading` → `Archive · 2001 matching`），为设计行为。
  - `+` 记录 sheet：点标题输入框弹出软键盘、sheet 上移避让；软键盘点 `c/a/t` → 标题 `cat`；返回键仅收键盘、sheet 保留；点 `✓ Log session` 关闭 sheet，周汇总 8h35m→9h20m（116%）、`AI CO-PILOT Human 5 rev#5`、`Today · 3h logged` 并新增 `cat / Reading · Logged on device / 45m`。
  - 生命周期：HOME 后回前台恢复同进程状态；横屏旋转重排、恢复竖屏（同 task/pid，进程存活；manifest `configChanges` 含 `orientation|screenSize|screenLayout|smallestScreenSize|uiMode|keyboard|keyboardHidden`，配置变化不重建 Activity）；`cmd uimode night no/yes/auto` 实测应用随系统浅色/深色即时切换（浅色白底黑字、深色底白字、active 胶囊配色相应反转），状态栏图标同步适配。
  - 无障碍：Today 树 20 节点（`Recap ↗`、`Mon 14`…`Sun 20`、`AI Co-Pilot Insight rev #1`、`Action Log (1 entries)`、`Today`/`+`/`My shelf`/`10k` 均 clickable）；`+` sheet 树 16 节点（`×`、`Session title`/`Minutes`/`2026-12-25`/`Remind`/`✓ Log session` 原生代理节点 + 虚拟文本节点，存在原生代理/虚拟节点重复暴露）。设备未启用任何无障碍服务（`accessibility_enabled=0`；Honor 读屏 `com.bjbyhd.screenreader_hihonor` 已安装未启用，无 TalkBack）。
  - **已知限制**：Daypulse 当前为纯内存态（force-stop 冷启动后回到种子数据，测试记录 `cat` 不保留；源码无持久化实现，iOS 同源）；无障碍仅暴露关键控件，hero 数字与会话行未做独立节点，`+` sheet 原生代理与虚拟节点重复，完整 TalkBack/读屏语音验收需人工开启读屏完成；底部导航 Android 为 Rust 文字胶囊 dock，iOS 为原生玻璃 tab bar + QR 入口（平台原生差异）；Honor 系统 FPS 浮层会遮住 header 部分文字（系统叠加，非应用缺陷）；无应用内主题切换控件（跟随系统）。
- 排障备忘：
  - Windows 上 Honor 的 ADB 接口只登记了厂商 GUID `{8a4d20a8-...}`，adb 只识别 Google USB GUID `{f72fe0d4-...}`；需在设备实例的 `Device Parameters` 中追加 `DeviceInterfaceGUIDs`（保留原值）并重启接口设备/重新插拔后才会出现 `adb devices`。
  - `adb shell input text` 不经过 `IronsideSurfaceView.IronsideInputConnection` 的 `commitText`/`sendKeyEvent`，自动化输入请点击系统软键盘按键。
  - 同一台手机上并行运行其他 `adb install`/`am start` 会抢走焦点，Honor 会把失焦的安装确认页记为 `INSTALL_FAILED_ABORTED: User rejected permissions`；安装前确保没有并行设备操作。
  - `NotoSansSymbols-*` 已加入字体发现（覆盖 `☾/☀` 等主题符号）；`NotoColorEmoji.ttf`/`HnEmoji.ttf` 等 Emoji 位图字体必须排除，否则 cosmic-text 会把 `↗` 分配给 Noto Color Emoji 并由 Swash 栅格化为 1×0 空蒙版，导致符号留白。见 `mobile_fonts/android.rs` + `tests.rs`（3 项单测通过）。
  - 磁盘空间紧张时 debug 构建可能因 `libironside_ui.a` 写入失败报 `os error 112`；清理 `target/debug/examples`、`target/debug/incremental`、`target/aarch64-linux-android/debug/incremental` 即可恢复。
