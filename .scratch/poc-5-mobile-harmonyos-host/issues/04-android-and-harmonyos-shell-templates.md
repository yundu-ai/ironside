# 04: Android（JNI）与 HarmonyOS（N-API / XComponent）薄壳模板与桥接适配

**What to build:** 为 Android（Kotlin + JNI / `ANativeWindow`）与 HarmonyOS（ArkTS `XComponent` + N-API / `OHNativeWindow`）提供统一转发至 **AppController** 的桥接适配层、最小原生工程薄壳模板与构建说明，确保三端对外生命周期契约完全一致。

**Blocked by:** `02: 单指触摸映射与共享 Todo List 移动端无头闭环`

**Status:** done

- [x] 提供 Android 侧 JNI / `android-activity` 桥接适配层与最小 Kotlin 原生薄壳模板，将 `ANativeWindow`、尺寸倍率、单指触摸与前后台回调统一转发至 **AppController**
- [x] 提供 HarmonyOS 侧 N-API 桥接适配层与最小 ArkTS `XComponent` 薄壳模板，将 `OHNativeWindow`、尺寸倍率、单指触摸与前后台回调统一转发至 **AppController**
- [x] 两端薄壳均不包含业务逻辑，默认挂载共享 Todo List 组件，并附带对应 Android NDK / HarmonyOS DevEco 构建运行说明
- [x] 提供不依赖真实手机 SDK 的桥接参数转换与状态转发契约测试，并在 GitHub Actions 可达交叉目标（如 Android target）上验证编译/类型检查（本机已通过参数映射契约测试，Android NDK / DevEco 实机编译待对应 SDK 环境补验）
