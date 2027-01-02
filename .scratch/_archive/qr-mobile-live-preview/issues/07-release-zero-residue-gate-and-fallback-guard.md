# 07: 生产零残留门禁与自定义原生桥接回退提示

**What to build:** 收口 Ironside Preview 的生产安全护栏与清晰的能力边界提示。将预览服务端、二维码输出、LAN 监听以及 iOS Preview 专用权限全部纳入发布零残留自动化门禁，确保生产 Release 包与零 Web DOM/零调试残留红线 100% 一致；同时当开发者的业务工程包含自定义 Swift / Kotlin / ArkTS 原生桥接代码时，`is dev --qr` 自动检测并给出明确提示，引导回退使用 `is run` 构建自定义 Development Build。

**Blocked by:**
- 02: `is dev --qr` 长驻代理、终端二维码与热重载不断连保活
- 06: iOS 模块化 Embedder 扫码预览壳（Preview Host）与真机闭环

**Status:** resolved

- [x] `ironside-xtask` 发布审计与打包校验覆盖 Preview 零残留检查：Release 构建不含预览服务端、二维码模块、测试 Token 逻辑以及 iOS Release 包不含 Debug 专用局域网/相机预览权限残留
- [x] 纯原生零 `winit`、零 Web DOM 与全工作区交叉编译门禁全部通过
- [x] 当工程包含自定义平台原生桥接代码时，`is dev --qr` 给出清晰可读的边界说明与一键回退 `is run --target <platform>` 的指引
- [x] 端到端门禁测试覆盖上述零残留校验与自定义原生代码检测行为
