# 08: 控制面跨语言接口全量迁移至声明式生成绑定并清退手工 JNI/N-API 胶水（ADR-0030）

**What to build:** 将通用业务应用工厂、双向 **IME** 快照与文本上下文、**Accessibility** 快照与动作回流、**Agent Kernel** **Approval** 列表与裁决、调试快照以及系统视觉偏好等全部层 B 控制面接口迁移至 Rust 单一真源自动生成绑定，彻底清退重复的手工 JNI 与 N-API 胶水代码，实现跨三端类型安全、Emoji 零损 UTF-8 与 RAII 自动回收。

**Blocked by:** 04 (`04-bounds-safety-and-declarative-abi-codegen-infra`)

**Status:** resolved

- [x] 所有层 B 控制面接口（通用业务工厂、双向 **IME** 快照与上下文、无障碍快照与动作、**Approval** 列表与裁决、调试快照、系统视觉偏好）均迁入 Rust 单一真源定义并自动生成 Swift / Kotlin / ArkTS 强类型绑定
- [x] 同步清退原手工维护的重复 JNI C 与 N-API C 控制面胶水函数及 Swift/Kotlin/ArkTS 手写 JSON 解析样板，桥接层最终仅保留层 A 约 10–15 个零分配高频热路径 C-ABI 原语
- [x] 跨语言字符串传输全链路坚持标准 UTF-8 字节缓冲（彻底禁止 Android `NewStringUTF` / `GetStringUTFChars`），对象与回调句柄全量由 RAII 机制自动释放
- [x] 通过 4 字节 Emoji 往返、超长文本截断窗口、并发回调、RAII 零泄漏契约测试，以及 CI 中的 `xtask bindgen --check` 零漂移校验与三端编译器类型检查，单文件 ≤ 500 行
