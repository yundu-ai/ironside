# 06: 桌面三端安全签名自动更新核心（`AppUpdater`）与 `Agent Kernel` 治理集成（ADR-0031）

**What to build:** 为 Windows、macOS 与 Linux 桌面应用建立平台无关、密码学强校验且与人机协同治理原生融合的自动更新引擎：支持标准 `latest.json` 更新清单、强制 HTTPS 与内置公钥 Ed25519 分离签名校验、SHA-256 完整性核验、隔离暂存下载、重启原子替换与首启健康失败自动回滚，并在活跃编辑期间通过 **Capability**、**Approval** 与 **EditLease** 保护用户不被意外打断重启。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 定义平台无关 `AppUpdater` 协议与标准 `latest.json` 更新清单契约（覆盖 SemVer 版本、平台/架构映射、完整包与可选差分补丁 URL、SHA-256 校验和、Ed25519 分离签名与发布说明）
- [x] 强校验更新安全红线：拒绝明文 HTTP 更新源、篡改清单、错误公钥或 SHA-256 不匹配的载荷，校验失败立即中止并彻底清理暂存目录
- [x] 实现隔离暂存下载、原子版本切换与首启健康探针失败自动回滚至上一已知健康版本的确定性状态机
- [x] 将「检查更新」「后台下载」「应用重启替换」接入 **Agent Kernel** 的 **Capability** 策略与 **Approval** 确认机制，在检测到活跃 **EditLease** 时安全延迟重启并在 **Action Log** 留下完整审计记录
- [x] 通过端到端本地模拟更新源测试（覆盖正常升级、验签失败、明文拦截、**EditLease** 保护、**Approval** 裁决与首启失败自动回滚），满足全平台交叉 `clippy` 与单文件 ≤ 500 行红线
