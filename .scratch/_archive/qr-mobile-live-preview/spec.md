# Spec: 基于 Remote `RenderScene` 的移动端扫码本地真机预览（Ironside Preview）

Status: ready-for-agent
ADR: ADR-0042

## Problem Statement

开发者在物理 iOS 或 Android 真机上迭代 Ironside 界面时，即便已有统一构建命令收口了编签部署，每次修改一行 Rust 代码仍需要重新交叉编译移动端静态库、重打包原生薄壳、重新签名并通过 USB 或无线调试安装重启，单次反馈环长达 10–30 秒。这让日常 UI 排版、亮暗主题适配、安全区微调与表单交互验证变得非常沉重。

同时，Ironside 坚持纯原生零 Web 运行时、零 JS/WebView 的架构红线，且移动端系统（特别是 iOS W^X）禁止从网络动态下载并执行未签名的 ARM64 原生机器码，因此无法照搬 Expo React Native 下发 JS Bundle 的模式。开发者需要一种合规、零脚本运行时、又能像 Expo Go 一样“终端扫码即连、保存代码即看真机效果”的本地真机预览体验。

## Solution

提供 **Ironside Preview** 本地真机扫码预览工作流：开发者只需在手机上**安装一次**轻量通用的原生预览壳 App，在开发机终端运行带有二维码预览模式的 `is dev` 命令，手机扫码即可与开发机建立局域网（或 USB 有线转发）长连接。

业务逻辑（`KernelApp`、`Runtime`、布局引擎与场景构建）继续在开发机本地高速增量编译运行，开发机按手机上报的真实视口尺寸、DPI、安全区、系统亮/暗主题与动态字号倍率构建结构化的 `RenderScene` 与 `.native()` 原生控件描述，流式推送至手机端；手机端直接调用本地 Metal/Vulkan **GPU Renderer** 与真实操作系统原生控件（通过 **Native View Island**）进行 1:1 真机渲染，并将触控、手势、软键盘 **IME**、原生控件事件及端侧调试事件实时回传开发机。源码修改重编期间，由长驻的 CLI 代理保持手机连接不断并结合 `Action Log` 恢复页面状态，实现“扫一次用一天、改代码秒级真机刷新”的纯原生开发体验。

## User Stories

1. 作为 Ironside 应用开发者，我希望在终端运行 `is dev --qr` 时直接看到清晰的二维码和连接地址，以便无需手工输入 IP 即可用手机快速连接本地开发机。
2. 作为使用多网卡或 VPN 环境的开发者，我希望 `is dev --qr` 默认优先选择活跃的局域网 Wi-Fi 地址，同时支持通过 `--host` 手动覆盖监听地址，以便避免二维码指向手机不可达的虚拟网卡。
3. 作为调试 120Hz 惯性滚动与弹簧动效的开发者，我希望预览模式同时支持 `--usb` 有线端口转发指引（iOS `iproxy` / Android `adb reverse`），以便在需要亚毫秒级延迟时绕过 Wi-Fi 抖动。
4. 作为移动端真机测试者，我希望在手机上只需安装一次通用的 Ironside Preview 预览壳 App，通过扫码即可连接任意本地 Ironside 工程，以便免去为每次 UI 改动反复签名重装的等待。
5. 作为在局域网协作环境工作的开发者，我希望每次预览会话都自动生成高熵一次性随机 Token 并在握手阶段强制校验，以便局域网内的其他设备无法未经授权接入我的本地开发会话。
6. 作为同时在多台设备（如 iPhone 与 iPad、或真机与桌面模拟客户端）核对适配的开发者，我希望单个开发机预览会话支持多个客户端同时连接，以便一次改代码即可在多台设备上同步观察效果。
7. 作为高频修改 Rust 界面代码的开发者，我希望在保存源码触发增量重编和业务进程重启期间，手机端的网络连接保持不断开且顶部展示轻量「Rebuilding…」提示，以便无需反复重新扫码或手动重连。
8. 作为正在调试深层子页面或表单草稿的开发者，我希望业务进程热重载后能自动借助 `Action Log` 恢复先前的 `Revision` 状态并立刻推送新首帧到手机，以便不必在真机上反复点击导航回到原现场。
9. 作为关注真机视觉还原度的开发者，我希望手机端接收结构化的 `RenderScene` 并使用本地原生 GPU 渲染（而非压缩视频流），以便在真机上验收真实视网膜锐度、系统原生字体渲染与精确配色。
10. 作为使用灵动岛、刘海屏、横竖屏旋转与系统亮/暗模式的开发者，我希望手机端在握手及环境变化时自动上报真实视口逻辑尺寸、Scale/DPI、SafeArea、平台标识、系统亮/暗主题、Dynamic Type 字号倍率与 Reduce Motion 偏好，以便开发机按真实真机条件完成布局与重绘。
11. 作为在界面中使用 `.native()` 表单控件的开发者，我希望手机预览壳通过 **Native View Island** 真实挂载系统的 `TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select` 与 `Switch`，以便在扫码预览阶段就能直接测试真机键盘类型、日期滚轮与系统交互手感。
12. 作为在真机原生输入框中快速打字的测试者，我希望预览协议对 `.native()` 控件实施严格的修订号回环去重守卫，以便在局域网 RTT 延迟下连续输入时不会发生光标回跳或字符覆盖。
13. 作为通过 AI Agent（经 MCP）与真机协同联调的开发者，我希望当 AI Agent 在开发机侧通过 `Action` 修改表单或页面状态并推进 `Revision` 时，手机端的 `.native()` 控件与 GPU 画面能够立即同步更新，以便验证真实的人机协同与 `EditLease` 保护。
14. 作为使用中文拼音输入法的移动端测试者，我希望手机端的软键盘 **IME** 预编辑、候选词上屏与键盘高度变化能实时同步至开发机，以便验证中英混排输入与键盘避让布局。
15. 作为在真机上拖拽、滚动或唤起键盘的测试者，我希望手机端对高频连续输入事件（指针移动、滚动增量、逐帧键盘高度插值）自动进行帧合并上报，以便避免 120Hz 回调在 Wi-Fi 下造成队列积压和卡顿。
16. 作为页面包含大量图片与矢量图标的开发者，我希望位图（按 `ImageId`）与 `VectorGraphic`（按内容哈希）走按需拉取与端侧 LRU 缓存去重，以便 60fps 持续交互时不重复传输静态资源、显著降低带宽占用。
17. 作为处于弱网或瞬时 Wi-Fi 抖动环境的开发者，我希望手机端对收到的下行帧按单调帧序号丢弃乱序旧帧并采用 1-slot 合并渲染，以便画面始终追随最新状态而不会越积越慢。
18. 作为在开发机上排查真机卡顿或异常的开发者，我希望手机预览壳能将端侧渲染帧耗时、掉帧计数等调试指标回传至开发机的 `Inspector` 与 MCP 观测面，以便在一个地方同时看到宿主机排版与真机渲染的性能瓶颈。
19. 作为底层框架维护者，我希望开发态的序列化耗时、载荷字节数与输入 RTT 仅通过 `ironside-debug` 的零残留埋点记录，不向 Layer 1 引入任何网络或序列化依赖，以便严格维护五层单向架构红线。
20. 作为工程包含自定义 Swift/Kotlin 原生桥接代码的开发者，我希望在尝试扫码预览时系统能清晰提示通用预览壳的能力边界并指引回退到 `is run` 构建自定义 Development Build，以便不会误以为是框架故障而浪费排查时间。
21. 作为准备发布正式版 App 的开发者，我希望所有局域网预览服务端、二维码输出以及 iOS 本地网络/相机权限声明都严格隔离在开发态工具与 Debug 配置中，以便生产 Release 包保持 100% 零预览残留、零调试残留与零 Web DOM 残留。
22. 作为协议演进维护者，我希望握手阶段支持编解码格式能力协商（首期支持 JSON 便于抓包排查，后续无缝切换紧凑二进制与可选压缩），以便在不破坏客户端兼容性的前提下持续压低帧传输开销。

## Implementation Decisions

- **两段式长驻代理架构**：由长驻的 `ironside-cli`（`is dev --qr`）进程独占局域网 TCP 监听端口并管理全部已连接移动端预览会话；被文件监听器增量重编重启的业务 App 进程仅通过本机进程间通信（Unix Domain Socket / Win32 Named Pipe）接入该代理。业务进程重编期间，代理向已连接手机发送 `Rebuilding` 状态通知并维持 TCP 连接不断，待新业务进程启动并通过 `Action Log` 恢复状态后无缝切换推送新首帧。
- **纯原生矢量场景流（Remote `RenderScene`）**：宿主机侧运行完整的 `KernelApp`、`Runtime`、布局引擎与场景构建器，输出结构化 `RenderScene` 与 **Native Control Binding** 描述符；手机端不执行下载的脚本或机器码，也不接收像素视频流，而是将收到的场景直接交由端侧 **GPU Renderer** 与 **Native View Island** 原生绘制与挂载。
- **五层架构职责边界**：
  - Layer 1 `ironside-debug` 严守零外部依赖红线，仅通过现有宏与计数器接口记录场景编码耗时、帧体积与输入 RTT；
  - Layer 2 `ironside-core` 为 `RenderScene`、`DrawCall`、`SceneTextStyle`、`SceneCursor` 及相关几何/样式类型补齐 `serde` 序列化与反序列化契约，直接复用已具备 `serde` 能力的 `.native()` 控件描述与事件类型；
  - Layer 5 `ironside-devtools` 新增高内聚预览子模块，负责版本化长度前缀帧协议、带 128-bit 一次性 Token 鉴权与心跳超时的多客户端局域网 TCP 服务端、按 `ImageId` 与 `VectorGraphic` 内容哈希双重去重的资产缓存协商，以及端侧 `DebugEvent` 向现有 `Inspector` 状态的回流；
  - Layer 5 `ironside-cli` 负责 `is dev --qr` / `--host` / `--usb` 编排、活跃局域网网卡自动探测，以及零重依赖纯 Rust 终端 Unicode 半块字符二维码渲染（连接串格式为 `ironside-dev://<host>:<port>?token=<ephemeral-token>&v=1`）；
  - 移动端原生薄壳（首期优先接入模块化 iOS **Platform Embedder**，协议层同步面向 Android 对齐）增加开发态 Preview Host 入口，承担扫码解析、TCP 建连握手、视口指标上报、场景消费渲染与输入回传。
- **帧协议与流控契约**：
  - 握手报文携带协议版本号、`encoding` 能力协商列表（首期支持 JSON，预留紧凑二进制与压缩协商位）、一次性会话 Token 与设备 `ViewportMetrics`；
  - 下行场景帧携带单调递增的 `frame_seq` 与 `kernel_revision`，客户端强制丢弃乱序旧帧并采用 1-slot 合并语义；
  - 静态资源采用引用 + 按需拉取机制：场景帧中仅传 `ImageId` 或 `VectorGraphic` 哈希引用，客户端本地缓存未命中时发起异步资产请求；
  - 上行高频连续事件（指针移动、滚动、键盘插值高度）在客户端按帧合并后再发送；`.native()` 控件采用修订号回环去重守卫，本地编辑态忽略旧修订号回推，仅接受更高 `Revision` 的远端状态覆写。
- **跨端字体度量与能力边界**：宿主机依据移动端上报的平台标识与动态字号缩放执行布局，并始终为可折行文本下发显式文本盒宽；明确约定 Remote Preview 面向日常布局、主题、安全区与交互快速迭代，像素级端侧字形度量终验仍以本地真机编译（`is run`）为准。
- **平台权限与生产零残留门禁**：iOS Preview 壳所需的局域网访问与相机扫码权限声明严格限定于 Debug/Preview 构建配置，不得进入生产 Release 配置；全部预览服务端与二维码逻辑严格位于开发工具链，继续受 `ironside-xtask` 的零 Web DOM 与零 Debug 残留审计守卫。

## Testing Decisions

- **测试原则**：只测试跨模块边界可观测的外部行为（握手成败、帧往返等价、断线重编保活、资产去重、事件合并、权限与零残留结果），不耦合内部线程模型、锁结构或私有数据结构。
- **核心端到端协议接缝（主接缝）**：在 `ironside-devtools` 集成测试中启动真实的 `PreviewServer`（绑定 loopback `127.0.0.1:0`），上游连接真实 `KernelApp` + `Runtime` + `SceneBuilder`（复用现有 `TestHarness` 驱动），下游连接真实 TCP `PreviewClient`，验证：
  - 正确 Token 握手成功与错误/缺失 Token 立即拒连；
  - 多客户端并发接入与同步收帧、乱序旧帧丢弃与 1-slot 合并；
  - `RenderScene` 跨网络序列化/反序列化无损等价，以及 `ImageId` / `VectorGraphic` 哈希引用触发单次按需拉取并命中缓存；
  - 上游业务进程模拟退出重启（推送 `Rebuilding` 状态 → 通过 `Action Log` 恢复状态 → 推送新首帧）期间，客户端 TCP 连接持续存活且状态不丢失；
  - 高频连续输入/键盘高度事件合并、`.native()` 控件 `sync_revision` 防光标回跳，以及客户端回传的 `DebugEvent` 可在 `Inspector` 查询接口中被观测。
- **CLI 与二维码接缝（复用现有 CLI 测试模式）**：对 `is dev --qr` / `--host` / `--usb` 的外部输出进行断言，验证连接串格式、高熵 Token 生成、Unicode 二维码矩阵可逆解码还原出完整原始连接串以及网卡覆盖逻辑。
- **发布门禁与平台编译接缝（复用现有门禁）**：
  - 复用 `ironside-xtask` 发布审计与零 Web/零 Debug 残留测试，确保生产 Release 构建无任何预览代码或权限泄露；
  - 复用移动端 ABI 自检脚本与 iOS SDK `swiftc -typecheck` 守卫 Preview Host 的编译与控制面零漂移。
- **代码库先例**：参考现有 `ironside-devtools` 的本地 `Debug Mode` 持久化流集成测试（`LocalAttachSession` 与 `InspectorRpcState` 端到端测试）、`TestHarness` 无头渲染测试以及 `ironside-cli` 的 `dev` 重载命令测试。

## Out of Scope

- 不支持向移动端下发 JS、Lua 或任何脚本代码，不引入 WebView 预览容器。
- 不支持从网络动态下载并执行未签名的原生 ARM64 `.dylib` / `.so` 机器码。
- 本阶段不实现基于 `wasm32-wasip2` / `wasmtime` 的端侧离线沙箱执行模式。
- 不实现公网中继打洞（Tunnel / Cloud Relay），首期仅支持同局域网 LAN 直连与 USB 本地端口转发。
- 不支持在通用预览壳中动态加载业务工程自定义的 Swift / Kotlin / ArkTS 原生桥接代码（该场景直接回退 `is run` 自定义构建）。
- 本阶段不包含移动端离线打包分发至 App Store / TestFlight 的商店提审流程。

## Further Notes

- 分阶段落地顺序遵循 ADR-0042：
  1. **Phase 1**：`ironside-core` 场景序列化契约 + `ironside-devtools` 预览协议与往返测试；
  2. **Phase 2**：`ironside-devtools` 长驻多客户端预览代理与资产缓存 + `ironside-cli` `is dev --qr` 终端二维码与端到端 loopback 测试；
  3. **Phase 3**：iOS 模块化 Embedder Preview Host 真机闭环（物理 iPhone 扫码预览 `Daypulse` 与保存热刷新），随后对齐 Android 预览壳。
- 涉及的既有 ADR 依赖与一致性核对：ADR-0019（`ironside-debug` 零依赖与 `Debug Mode`）、ADR-0024 / ADR-0026（纯原生六端与零 WebView 红线）、ADR-0029（1-slot 合并渲染语义）、ADR-0030（声明式跨语言 ABI）、ADR-0034（`is dev` 与 `Action Log` 状态保活）、ADR-0041（统一 `.native()` 原生控件与模块化 iOS Embedder）。
