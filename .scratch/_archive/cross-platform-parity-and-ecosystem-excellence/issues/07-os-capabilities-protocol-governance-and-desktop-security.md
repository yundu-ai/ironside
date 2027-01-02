# 07: 八大原生 OS 能力协议、`Agent Kernel` 治理融合与安全/权限/生物识别桌面闭环

**What to build:** 建立面向六大原生平台的统一系统能力纯协议与默认拒绝治理底座，覆盖安全凭据存储、动态权限状态机、生物识别认证、本地与推送通知、系统分享与文件/相册选择、深链接与通用链接、多模态 **Clipboard** 以及设备网络电量热节流观测 8 大能力，并全部无缝融合 **Agent Kernel** 的 **Capability**、**Approval** 与 **Action Log**；同时在 macOS / Windows / Linux 桌面三端率先零子进程打通安全凭据存储、动态权限查询与生物识别认证的端到端垂直闭环。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 共享核心协议层定义 8 大原生系统能力的零平台依赖请求/响应契约、明确错误码（拒绝、受限、永久拒绝、取消、不可用、不支持）与 `os.*` **Capability** 命名空间，不向核心层引入任何平台 SDK 重依赖
- [x] 提供 100% 确定性的无头内存替身实现，支持离线测试权限拒绝、用户取消、生物识别失败、低电量与热节流等全部分支路径
- [x] **Agent Kernel** 完成与系统能力的治理融合：未授权能力默认拒绝，高敏感系统操作触发 **Approval** 审批单挂起并将 **Actor**、目标能力与裁决记录写入 **Action Log**
- [x] 桌面三端零子进程原生落地首批 3 项安全核心能力：安全凭据存储（Keychain / DPAPI / Secret Service D-Bus）、动态权限查询与生物识别认证（LocalAuthentication / Windows Hello / Polkit 降级）
- [x] 自动化测试覆盖权限拒绝、审批流放行与桌面三端条件编译交叉 Clippy 零警告，严守单文件 `<= 500` 行与五层单向依赖红线
