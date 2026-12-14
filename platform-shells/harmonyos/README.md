# Ironside HarmonyOS 薄壳模板

本目录提供遵循 ADR-0011 的 HarmonyOS ArkTS `XComponent` 薄壳模板，通过 N-API 与 `OHNativeWindow` 将触摸、尺寸与页面前后台生命周期转发给 Rust `AppController`。

## 构建说明（需 HarmonyOS DevEco Studio + OHOS NDK / `ohos-rs`）

1. 在 DevEco 工程中引入 `IronsidePage.ets` 作为入口页；
2. 配置 OHOS Rust 交叉工具链（`aarch64-unknown-linux-ohos`），通过 N-API 注册 `resumeSurface` / `detachSurface` / `onTouch` / `renderFrame` 回调并调用 `ironside_ui::mobile_bridge::map_harmony_touch_type` 映射 ArkUI `TouchType`；
3. 将编译产物 `libironside_ui.so` 放入 `entry/libs/arm64-v8a/` 后运行。
