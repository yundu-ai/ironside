# 04: 防抖文件监听、`Action Log` 双层状态保活热重载与 `--usb` 自动有线转发

**What to build:** 为 `is dev --qr` 补齐对标 Expo 的日常开发热循环——修改并保存 Rust 源码、主题令牌或资产文件后，开发机自动防抖识别并走对应热更新路径（资产令牌亚 50ms 热载、`--hotpatch` 热补丁或增量重编重启）；整个重编重启期间已连手机保持不断连并在顶部展示 `Rebuilding...`，新业务进程启动后自动恢复 **Action Log** 语义状态与路由/滚动/输入草稿瞬态并秒推新首帧；配合 `--usb` 自动托管 `iproxy`/`adb reverse` 端口转发，实现一键亚毫秒级真机调优体验。

**Blocked by:** 03: 长驻 `Preview Relay`、全双工本机 IPC 与稳定 `DiscoveryRegistry` 汇聚

**Status:** ready-for-agent

- [ ] `is dev --qr` 落地 150ms 防抖文件监听循环（自动忽略 `target/`、`.git/`、`.scratch/` 等构建与临时目录），按变更类型分流至 Level 1 令牌/资产热载、`--hotpatch` Level 2 热补丁或增量重编重启子进程；重编期间 **Preview Relay** 维持移动端 TCP 连接不断、广播 `Rebuilding` 状态并保持 `DiscoveryRegistry` 发现端点持续有效
- [ ] 业务进程侧接入状态保活快照读写与重放：受控重启前原子保存 **Action Log** 尾部及轻量 UI 瞬态（当前路由、主滚动偏移、输入框草稿），新进程启动后先重放 **Action Log** 恢复 **Revision** 再还原瞬态并立刻推送新首帧
- [ ] 当业务改动导致 **Action** 参数 Schema 与旧快照不兼容时，终端输出清晰诊断告警并自动安全回退到干净初始状态启动；同时支持终端按 `r` 键及来自 **Preview Client** 悬浮菜单的冷重置指令清空状态并重建首帧
- [ ] `--usb` 模式自动探测本机 `iproxy`（iOS）与 `adb`（Android），可用时自动拉起并托管有线端口转发子进程并在会话退出（含信号中断）时干净回收，缺失工具时优雅退化为打印安装与手工命令指引
- [ ] 通过自动化集成测试验证：模拟源码变更触发业务子进程退出重编与新进程接入全程客户端 TCP 不断连、状态双层恢复成功、Schema 破坏安全回退以及工具链适配器下的 `--usb` 托管与降级路径；全量 Clippy 与单文件 `<= 500` 行检查通过
