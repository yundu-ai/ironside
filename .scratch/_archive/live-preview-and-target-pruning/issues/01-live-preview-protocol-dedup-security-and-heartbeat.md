# 01: `Live Preview` 协议契约统一、矢量真去重与安全心跳加固

**What to build:** 让 **Live Preview** 的场景流传输在局域网与本机回环下真正做到低带宽、高安全、不断链自愈，并与本地原生控件渲染共享唯一数据契约——开发者在预览包含大量矢量图标、位图与 `.native()` 表单控件的界面时，网络载荷不再每帧重复发送完整 **VectorGraphic** 数据，服务端仅绑定授权网卡并校验高熵系统级随机 Token、自动踢除半开僵尸连接，且开发态帧遥测严格零残留并准备好接入活进程 **Inspector**。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 核心层将此前分离的本地与远端 **Native Control Binding** 快照结构统一为单一可序列化 DTO（包含控件标识、布局矩形、裁剪矩形、圆角、强调色、暗黑标记、可见与遮挡状态、控件描述符与 `sync_revision`），本地渲染与 **Live Preview** 协议往返无损一致
- [ ] 预览服务端在发送帧前将场景中的 **VectorGraphic** 绘制指令真正剥离为内容哈希引用（与位图 `ImageId` 一致），客户端仅在本地 LRU 缓存未命中时通过按需资产请求拉取并在提交渲染前完成水合还原，经 loopback 测试证实重复帧不再携带内联矢量数据
- [ ] 局域网模式严格绑定探测到或 `--host` 指定的具体网卡地址，`--usb` 模式强制绑定本机回环地址（仅在显式开启全网卡选项时允许监听通配地址）；服务端校验 Token 非空且满足至少 128-bit 熵，Windows 平台使用系统级 CSPRNG（`BCryptGenRandom`）生成会话 Token
- [ ] 服务端与参考客户端实现周期性 `Ping`/`Pong` 心跳与读超时闲置断连（默认 5 秒心跳、15 秒剔除半开连接），并将 `Hello` 握手超时切换为基于单调时钟截止时间判定
- [ ] 预览服务端全部调试埋点统一改为 `ironside-debug` 零残留宏（覆盖序列化耗时、帧体积、下行帧率与上行输入 RTT），维持 Layer 1 `ironside-debug` 零外部依赖；同时向 `DebugModeGuard` 开放共享实时事件缓冲访问接口，使远端客户端上报的 **Debug Event** 可直接汇入活进程 **Inspector**
- [ ] 通过真实 TCP loopback 集成测试、全工作区格式化、本机与 Linux/Windows 交叉 Clippy 零警告以及单文件 `<= 500` 行红线检查
