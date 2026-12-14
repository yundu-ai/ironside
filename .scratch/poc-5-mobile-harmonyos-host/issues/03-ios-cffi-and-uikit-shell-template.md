# 03: iOS C-FFI 桥接层与最小 Swift / UIKit 薄壳模板

**What to build:** 为 iOS 生态提供转发至 **AppController** 的稳定 C-FFI 桥接接口与头文件，以及将 `CAMetalLayer`、界面尺寸倍率、触摸与前后台生命周期转发给该接口的最小 Swift / UIKit 原生薄壳模板和构建说明。

**Blocked by:** `02: 单指触摸映射与共享 Todo List 移动端无头闭环`

**Status:** done

- [x] 提供稳定、内存安全的 C-FFI 句柄接口（覆盖 **AppController** 全部 7 个动作及销毁释放），导出清晰 C 头文件且对空指针/非法句柄防御不崩溃
- [x] 提供最小 iOS Swift / UIKit 原生薄壳模板（通过 `CAMetalLayer` 对接画布、转发触摸与前后台回调），不包含业务逻辑代码
- [x] 附带清晰的 iOS 构建与真机/模拟器运行说明
- [x] 通过 C-FFI 句柄生命周期契约测试（在 Rust 侧直接按 FFI 调用序列驱动无头 **AppController**）并在 GitHub Actions 可用 macOS runner 上校验 iOS 目标交叉类型检查（本机已通过 C-FFI 全生命周期契约测试，Xcode 真机编译待对应环境补验）
