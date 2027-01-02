# 04: 层 A 热路径 `__counted_by` 边界加固与声明式跨语言 ABI 代码生成基础设施（ADR-0030）

**What to build:** 建立面向百级跨端接口规模的可持续跨语言 ABI 底座：明确冻结约 10–15 个 120Hz 高频零分配 C-ABI 热路径入口并用兼容标准 C11 的 header-only `__counted_by` 宏加固全部指针与长度配对；同时在第 5 层落地 Rust 单一真源到 Swift / Kotlin / ArkTS 的声明式绑定自动生成工具与零漂移校验入口，彻底终止手工扩张 JNI/N-API 胶水。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 明确划分层 A 高频热路径 C-ABI（表面挂载/重建、尺寸缩放、帧渲染、时钟步进、截止时间查询、多指触控、四向安全区、前后台挂起与句柄销毁）与层 B 控制面声明式生成边界，并文档化接口分级契约
- [x] C 桥接头文件按 `adopt-c-bounds-safety` header-only 规范为所有成对的缓冲区指针与长度参数补齐条件 `__counted_by` 边界注解，同时通过严格 C11 `-Wall -Wextra -Werror` 与 Apple Clang 类型校验
- [x] 落地 Rust 单一真源声明式跨语言绑定生成链路（覆盖 iOS Swift、Android Kotlin 与 HarmonyOS ArkTS 的强类型结构体/枚举/错误/标准 UTF-8 字符串与 RAII 对象句柄生成），并严格隔离在第 5 层不污染第 1–4 层可发布 core crate 依赖树
- [x] `ironside-xtask` 新增 `bindgen` 与 `bindgen --check` 零漂移校验子命令，并打通首批控制面接口的端到端自动生成、编译校验与离线契约测试
- [x] 通过全平台交叉 `clippy`、零 Web DOM / 零 Debug 残留审计与单文件 ≤ 500 行门禁
