# 05: 统一三端移动/鸿蒙通用业务工厂 ABI 签名并落地编译器级 ABI 门禁

**What to build:** 建立 Rust C-FFI 导出函数、C 桥接头文件与 iOS / Android / HarmonyOS 三端原生壳之间的单一 ABI 真相源与编译器级强校验：修复当前 iOS 原生壳调用通用应用注册入口的参数签名漂移，统一三端启动时优先装载通用业务应用工厂并仅在未注册时回退演示应用，并将跨语言 ABI 检查升级为真实编译器类型校验以彻底杜绝签名错位漏网。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 明确并统一通用业务应用工厂的 C-FFI 签名契约（清晰区分默认无名工厂入口与按名称查找的命名工厂入口），使 Rust `extern "C"` 导出、C 桥接头文件、JNI 封装、N-API 封装与三端原生壳调用在函数名、参数个数与精确 C 类型上 100% 一致
- [x] iOS、Android、HarmonyOS 三端原生壳启动逻辑全部统一为优先尝试挂载通用业务注册工厂、未注册时自动回退至演示 `TodoKernel` 工厂，移除 Android 与 HarmonyOS 壳对演示工厂的硬编码绑定
- [x] 移动契约校验脚本升级为包含真实 C11 头文件语法/原型校验及目标语言编译检查（在具备对应 SDK 的环境运行 Swift / Kotlin / C 编译器核对，缺失 SDK 时显式标注原因而非静默放行），并在 macOS CI Runner 上强制执行 iOS 模拟器静态库交叉编译与 Swift 原生壳编译门禁
- [x] 通过移动端离线 C-FFI 与通用业务应用装配集成测试，验证自定义非演示 **KernelApp** 可通过通用入口完整启动并交互，满足单文件 ≤ 500 行与全平台 `clippy` 门禁
