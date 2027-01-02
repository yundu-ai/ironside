# 02: `is dev --qr` 长驻代理、终端二维码与热重载不断连保活

**What to build:** 在 `is dev --qr` 中提供长驻的局域网 Preview Relay 代理与终端二维码输出，实现“扫一次用一天、改代码热重载不断连”。CLI 自动探测活跃局域网 Wi-Fi 地址（并支持 `--host` 手动覆盖与 `--usb` 有线端口转发指引），在终端用纯 Rust Unicode 半块字符打印可扫描二维码（载荷包含连接地址、端口、一次性 Token 与协议版本）。被监听的业务 App 进程通过本机 IPC 接入该代理；当源码变更触发业务进程增量重编与重启时，代理保持所有已连接客户端的 TCP 会话不断开并下发 `Rebuilding` 状态提示，待新业务进程启动并通过 `Action Log` 恢复先前 `Revision` 状态后立即无缝推送新首帧。

**Blocked by:** 01: 最小端到端 Remote `RenderScene` 握手与帧推送闭环

**Status:** resolved

- [x] `is dev --qr` 启动长驻代理并在终端打印连接串（`ironside-dev://<host>:<port>?token=<token>&v=1`）及 Unicode 半块字符二维码
- [x] 生成的终端二维码矩阵经测试解码器可无损还原出完整原始连接串，且不引入重型图像编码依赖
- [x] 默认优先选择活跃局域网网卡地址，`--host` 可显式覆盖监听与二维码地址，`--usb` 输出对应的 iOS `iproxy` / Android `adb reverse` 有线转发指引
- [x] 端到端集成测试模拟上游业务进程退出与重启：期间下游客户端 TCP 不断开、收到 `Rebuilding` 状态通知，新进程通过 `Action Log` 恢复状态后客户端自动收到新首帧且页面状态保持一致
- [x] 代理进程正常退出时立即释放监听端口并清理临时本机 IPC 端点
