# Ironside HarmonyOS 薄壳模板

本目录提供遵循 ADR-0011 与阶段 3B **Agent Kernel** 协同契约的 HarmonyOS ArkTS `XComponent` 薄壳模板，通过 N-API 与 `OHNativeWindow` 将触摸、软键盘输入、审批裁决与页面前后台生命周期转发给 Rust `AppController`。

## N-API 线程安全函数与零 UAF 边界规范

1. **非阻塞主线程派发（防死锁红线）**：N-API 胶水层通过 `napi_create_threadsafe_function` 包装 ArkTS 重绘回调，并将其句柄作为 `user_data` 传入 `ironside_app_set_redraw_callback`。后台 `ironside-agent-kernel` 工作线程触发回调时，只能调用 `napi_call_threadsafe_function(tsfn, NULL, napi_tsfn_nonblocking)` 异步派发到 ArkUI JS 主线程，严禁阻塞或直接重入 `ironside_app_*` FFI。
2. **退订静默与 `release_fn`**：在配套 `release_fn(user_data)` 中调用 `napi_release_threadsafe_function(tsfn, napi_tsfn_release)`。Rust 严格保证先 `drop(KernelSubscription)` 等候所有在途回调返回后，再精确调用一次 `release_fn`。
3. **前后台租约收口**：`onPageHide` 调用 `onBackground()`（委托 `ironside_app_on_background`）释放焦点、人类 **EditLease** 与 GPU **Surface** 同时保持 `KernelHandle` 活跃；`onPageShow` 重建 **Surface** 后自动 `sync_now()` 追平最新 **Revision** 并渲染首帧。
4. **触摸与审批映射**：N-API 层使用 `ironside_ui::mobile_bridge::map_harmony_touch_type` 映射 ArkUI `TouchType`，并在读取 `ironside_app_pending_approvals_json` 后立即调用 `ironside_string_free`。

## 打包与依赖隔离说明

- `crates/ui/Cargo.toml` 已配置 `crate-type = ["rlib", "staticlib", "cdylib"]` 并将直接依赖 `winit` 隔离在可选 `desktop-winit` feature 后，可通过 `--no-default-features --features bitmap,mobile-bridge` 编译产出 `libironside_ui.so` 与 `libironside_ui.a`（供 `napi/CMakeLists.txt` 链接）。
- `napi/ironside_napi.c` 与 `IronsidePage.ets` 已集成 `@kit.IMEKit` / `TextInput` 输入法预览与 `exportA11ySnapshotJson` / `dispatchA11yActionJson` 无障碍桥接。
- 注：完整 `aarch64-unknown-linux-ohos` 交叉链接仍需本机安装 HarmonyOS NDK。

## `@ironside/shell` ohpm HAR 分发（ADR-0048）

示例 `entry` 已不再引用工作区本地模块 `file:../ironside`，而是通过 ohpm 本地 HAR 依赖消费构建产物：

```json5
// entry/oh-package.json5
"dependencies": {
  "@ironside/shell": "file:../vendor/ironside.har"
}
```

构建闭环（一条命令自动重编 Rust `.so`、`hvigorw assembleHar`、复制 HAR 到 `vendor/ironside.har`、`ohpm install --all`、再 `hvigorw assembleHap`）：

```bash
export TOOL_HOME=/Applications/DevEco-Studio.app/Contents
export DEVECO_SDK_HOME="$TOOL_HOME/sdk"
export PATH="$TOOL_HOME/tools/hvigor/bin:$TOOL_HOME/tools/ohpm/bin:$TOOL_HOME/tools/node/bin:$TOOL_HOME/sdk/default/openharmony/toolchains:$PATH"

bash platform-shells/scripts/build-harmonyos.sh --all --device --release
```

`vendor/ironside.har` 被 `*.har` 规则忽略，不纳入版本控制；脚本会在干净检出自动重新生成，并对 HAR 内文件时间戳归一化重打包，保证重复构建校验和与 `entry/oh-package-lock.json5` 稳定。外部干净 ArkUI 工程可复制该 HAR 或直接引用其路径（`file:/abs/path/ironside.har`），执行 `ohpm install --all` 后 `hvigorw assembleHap --mode module -p module=entry@default -p buildMode=release` 即可构建，页面通过 `import { IronsideHostView } from '@ironside/shell'` 接入，零 ArkWeb/DOM。

- HAR 当前仅含 `arm64-v8a` 原生库；公开 ohpm registry 发布仍待发布凭据，本机仅验证本地 `.har` 官方格式依赖。
- 六端模板 `is new --template six-platform` 会生成 `harmonyos/` ArkUI 工程与 `scripts/stage-shell-har.sh` / `scripts/build-hap.sh`，使用同一 `file:../vendor/ironside.har` 依赖。
