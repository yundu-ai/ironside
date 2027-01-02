# Spec: 移动端扫码本地真机预览（Live Preview）、六端按平台编译裁剪（Platform Slice）与纯原生运行期懒加载

Status: ready-for-agent
ADR: ADR-0042, ADR-0043

## Problem Statement

开发者在基于 Ironside 构建覆盖六大原生平台（Windows / macOS / Linux / Android / iOS / HarmonyOS）的应用时，正面临三类紧迫的工程与体验痛点：

1. **移动端真机迭代反馈环过长**：每次在开发机修改一行 Rust 界面或状态代码，都要重新交叉编译移动端静态库、重打包原生底座、重新签名并安装重启，单次耗时 10–30 秒。同时，Ironside 坚持纯原生零 Web 运行时、零 JS/WebView 的硬红线，iOS 亦强制 W^X 禁止运行期动态加载未签名 ARM64 机器码，无法照搬下发脚本包的做法；虽然仓库中已落下部分预览协议与扫码骨架，但开发机热重载代理与移动端原生渲染主链路仍未打通，无法在真机上实际看到远端画面并与现有 CLI / MCP / **Inspector** 联动。
2. **单端打包存在跨平台代码与依赖串台**：多端应用在正式上架时总是按单一平台独立编译与打包（如单独构建 iOS 产物或单独构建 Android 产物），但当前框架核心门面与平台层在单端编译时仍会无条件拉入终端渲染器、软件渲染器、桌面服务、桌面自动更新、其他移动端字体发现与触控映射等无关代码，业务脚手架也缺乏按平台隔离依赖与源码的标准结构，导致单端编译变慢、安装包膨胀且无法审计零串台。
3. **纯原生应用缺乏运行期按需懒加载原语**：应用规模增长后，若全部路由页面、重型位图/矢量资产与运行期 **Plugin** 在启动期一次性初始化，会抬高冷启动耗时与常驻内存占用，并在移动端触发内存告警。

## Solution

在严守纯原生六端零 WebView、五层单向依赖、第 4 层零横向依赖、Layer 1 `ironside-debug` 零外部依赖及单文件 `<= 500` 行红线的前提下，一体化交付三项协同能力：

1. **端到端移动端扫码本地真机预览（Live Preview，ADR-0042）**：开发者在手机上一次安装独立轻量的纯原生通用 **Preview Client**（同时支持自定义开发壳在 Debug 下按需复用），在开发机运行 `is dev --qr` 扫码直连局域网或 `--usb` 自动托管的有线转发通道。长驻的 **Preview Relay** 持有跨重启不断连的移动会话、二维码配对与统一本地发现端点（聚合 `Debug Mode` 观测与 **Agent Kernel** MCP 语义能力），业务进程按各已连设备真实视口指标与运行时 `TargetPlatform` 驱动无头 **AppController**（共享单一 `KernelHandle`）流式推送去重后的 **RenderScene** 与统一 **Native Control Binding** 快照；手机端由本地 **GPU Renderer** 与真实系统原生控件 1:1 渲染并回传合并后的交互与端侧 **Debug Event**，配合 150ms 防抖监听与 **Action Log** + 瞬态 UI 双层状态保活实现「扫一次用一天、保存即刷、不断连、保活状态」。
2. **六端编译期按平台与按能力裁剪（Platform Slice，ADR-0043）**：将门面层的渲染后端、插件、协议、桌面更新、移动桥接与内置示例全面转为按需可选特性，在平台层与 GPU 字体层严格按目标操作系统隔离为彼此独立的 **Platform Slice**，升级多端业务工程脚手架与目标独占打包流水线，并由 `xtask audit` 强制执行六端依赖树与产物符号零串台硬门禁，确保单独构建 iOS 时零 Android、HarmonyOS、桌面端与终端代码及依赖。
3. **纯原生 AOT 运行期按需懒加载三大原语（ADR-0043）**：合规绕过移动端动态下发机器码限制，在组件层、引擎层与插件层分别落地 **Lazy Route**（惰性路由实例化与 **Scope** 按策略回收）、`LazyAsset`（视口/路由触发异步解码、LRU GPU 纹理内存预算与系统内存告警自动回收，并与 **Live Preview** 按需资产拉取协同）以及 **Plugin** 声明式 `activation_events` 懒激活。

## User Stories

### 移动端扫码本地真机预览（Live Preview）

1. 作为 Ironside 应用开发者，我希望在终端运行 `is dev --qr` 并指定目标应用（通过 `--package`、`--bin` 或 `--example`）后立即看到清晰的终端二维码与连接串，以便手机一扫即连本地开发机。
2. 作为在多网卡或 VPN 环境下工作的开发者，我希望 **Preview Relay** 默认探测并严格绑定具体活跃局域网网卡 IP（仅在显式允许时才绑定全网卡），同时支持 `--host` 覆盖，以便避免暴露无意监听的接口或指向不可达地址。
3. 作为精细调优 120Hz 惯性滚动与弹簧手感的开发者，我希望运行 `is dev --qr --usb` 时工具自动强制绑定本机回环地址，并在本机存在 `iproxy` 或 `adb` 时自动拉起并托管端口转发子进程（退出自动清理；缺失工具时给出清晰降级指引），以便一键获得亚毫秒级低延迟预览。
4. 作为在局域网协作环境工作的开发者，我希望每次预览会话都使用跨平台系统级 CSPRNG 生成至少 128-bit 熵的一次性随机 Token 并在握手阶段强制校验，以便局域网内未授权设备无法接入我的本地会话。
5. 作为移动端测试者，我希望在手机上只需安装一次独立轻量的通用 **Preview Client**（不含无关业务 Demo 代码），就能扫码预览任意纯 Rust Ironside 工程，以便免去每次改界面都重新交叉编译和签名的 10–30 秒等待。
6. 作为维护含自定义原生桥接代码的开发者，我希望在自定义业务开发壳的 Debug 构建中也能按需复用同一套 **Preview Client** 入口，而在通用预览壳检测到自定义原生桥接时能收到清晰的 `is run` 回退指引，以便在两种开发模式间顺畅切换。
7. 作为同时对照手机、平板与桌面适配效果的开发者，我希望单个 **Preview Relay** 会话支持多台 **Preview Client** 与可选桌面窗口同时连接、共享同一份 **Agent Kernel** 状态与 **Revision**，且每台设备按自身真实逻辑尺寸、DPI、安全区、系统亮暗模式、动态字号倍率与减弱动态效果偏好独立排版，以便一处交互或改码多端同步核对。
8. 作为在 macOS、Linux 或 Windows 开发机上预览 iOS 界面的开发者，我希望应用中的纯视觉与导航布局差异（如底部栏避让）依据运行时 `TargetPlatform` 上下文判断，以便宿主机在 **Live Preview** 下 1:1 呈现目标移动端的真实界面布局。
9. 作为高频修改代码的开发者，我希望 `is dev --qr` 自动以 150ms 防抖监听源码与资产变更（忽略构建产物与临时目录），资产和主题令牌变更走亚 50ms 无重启热载，显式 `--hotpatch` 走热补丁，代码或 ABI 变更自动增量重编并重启业务进程，以便无需手动反复启停。
10. 作为正在调试深层页面与表单草稿的开发者，我希望源码重编重启期间手机端 TCP 连接持续保持、顶部展示轻量 `Rebuilding...` 状态提示，新业务进程启动后自动重放 **Action Log** 并恢复路由、主滚动偏移与输入草稿后立刻推送首帧，以便无需重新扫码也不必重复点回现场。
11. 作为重构 **Action** 参数契约的开发者，我希望当历史状态快照因 Schema 变更无法重放时，终端打印明确告警并自动安全回退到干净初始状态，同时支持在终端按 `r` 键或在手机悬浮菜单一键冷重置状态，以便不会因脏快照卡死开发流程。
12. 作为关注真机视觉还原度的开发者，我希望手机端接收结构化 **RenderScene** 并经 `preview-client` 特性接缝直接提交给本地 Metal/Vulkan **GPU Renderer** 渲染，以便在真机上验收原生字体、视网膜锐度、灵动岛安全区与精确色彩。
13. 作为使用 `.native()` 表单控件的开发者，我希望远端预览与本地运行共享完全一致的 **Native Control Binding** 快照契约（含裁剪框、强调色、暗黑标记与 `sync_revision`），使手机端真实挂载全部 6 类系统原生控件并在高速打字时通过修订号守卫杜绝光标回跳。
14. 作为使用中文拼音输入法与软键盘的移动端测试者，我希望手机端将触控手势、软键盘 **IME** 预编辑与提交、键盘高度插值、滚动增量与 `.native()` 控件事件全部回传开发机，并对高频连续事件自动按帧合并，以便流畅测试中英混排输入与键盘避让。
15. 作为页面包含大量图片与复杂矢量图标的开发者，我希望位图按 `ImageId`、**VectorGraphic** 按内容哈希在发送帧前真正剥离为引用，手机端仅在本地 LRU 缓存未命中时通过按需资产请求拉取并在渲染前水合还原，以便 60fps 交互下不重复传输静态资产。
16. 作为处于弱网或手机锁屏切后台场景的开发者，我希望客户端丢弃乱序旧帧并采用 1-slot 合并渲染，服务端与客户端具备周期性心跳与超时闲置断连机制，以便画面始终追随最新状态且不会遗留半开僵尸连接。
17. 作为联合 AI Agent 与真机联调的开发者，我希望 **Preview Relay** 持有跨业务重编稳定的本地发现端点，同时聚合只读 `Debug Mode` 接口与业务 **Agent Kernel** 的 MCP 语义能力，以便 `is observe`、`is actions`、`is invoke`、`is mcp` 与 **Inspector** 在业务进程重启前后无需重连即可持续观测与操控真机预览，并实时查看手机回传的帧耗时、掉帧与 RTT 等 **Debug Event**。
18. 作为框架底层维护者，我希望开发态预览遥测严格通过 `ironside-debug` 的零残留宏记录，不向 Layer 1 引入任何外部依赖，也不向 Layer 4 `ironside-protocol` 耦合局域网二进制帧流。
19. 作为准备上架正式版 App 的开发者，我希望移动端 `preview-client` 特性默认关闭、独立于生产稳定 ABI 之外，且相机与本地网络权限严格隔离在 Debug 配置中，由 `xtask audit` 守卫 Release 包零预览、零调试与零 Web 残留。

### 六端编译期按平台与按能力裁剪（Platform Slice）

20. 作为准备上架 iOS App Store 的开发者，我希望在单独构建 iOS Release 产物时完全不下载、不编译、不链接任何 Android、HarmonyOS、桌面端（窗口、菜单、托盘、桌面更新、桌面 OS 能力）或终端渲染器相关代码与依赖，以便大幅缩短构建时间并压低二进制体积。
21. 作为准备构建 Android 或 HarmonyOS 产物的开发者，我希望在单独构建对应目标时彻底排除 Apple 原生绑定、其他移动平台字体解析与触控映射、桌面端与终端代码，以便各端产物严格纯净。
22. 作为移动端包体敏感型业务的开发者，我希望门面层默认仅按需开启硬件 **GPU Renderer** 与本平台桥接，将 **Software Renderer**、**Plugin** 运行时、外部协议适配器与内置演示应用全部作为可选特性，以便在不需要 CPU 回退或内置示例时进一步瘦身。
23. 作为开发桌面三端（macOS / Windows / Linux）应用的开发者，我希望在构建任一桌面平台时不会编入移动端桥接层或其他桌面操作系统的原生宿主与依赖，以便保持依赖树干净与交叉检查高效。
24. 作为启动全新多端项目的开发者，我希望 `is new --template six-platform` 开箱即用生成「共享业务核心 + 按目标操作系统条件编译隔离的 **Platform Slice** + 目标专属依赖声明」标准工程结构，并示例区分编译期原生 SDK 边界与运行期 `TargetPlatform` 布局差异，以便团队从第一天就遵循零串台规范。
25. 作为超大型多端项目的架构师，我希望单包 **Platform Slice** 规范与多包 Workspace 组织方式遵循同一裁剪与审计契约，以便业务扩张时能无缝拆分独立平台包。
26. 作为负责发布打包的工程师，我希望 `is package --target <target>` 仅编译对应目标架构并仅收集对应目标平台壳工程与专属资源，绝不把其他平台的源码、脚本或资源打入最终分发包。
27. 作为维护仓库质量的 CI 负责人，我希望 `xtask audit` 自动对六大生产目标执行依赖树与 Release 产物符号零串台检查，以便任何意外引入跨平台依赖或代码泄漏的改动都在合并前被直接拦截。

### 纯原生运行期按需懒加载

28. 作为拥有数十个业务页面的应用开发者，我希望在导航容器中以 **Lazy Route** 注册页面工厂，未访问的页面在启动时不创建 **Component** 实例、不分配 **Scope**/**Signal**/**Memo**/**Effect**、不构建 **Widget Tree**，以便显著降低应用冷启动耗时与初始内存。
29. 作为追求低内存占用的移动端开发者，我希望离开 **Lazy Route** 时默认按 `DestroyOnPop` 自动销毁页面 **Scope** 并释放局部状态与订阅，以便长会话深层浏览后内存不会持续上涨。
30. 作为设计底部主导航 Tab 栏的开发者，我希望能够为高频切换的主页 Tab 显式声明 `KeepAlive` 卸载策略，以便切回 Tab 时保留表单输入与列表滚动位置而不必反复重建。
31. 作为构建图文/媒体密集型页面的开发者，我希望位图与重型 **VectorGraphic** 支持 `LazyAsset` 句柄，仅在组件首次进入视口或目标路由挂载时才在后台异步解码并经 UI 通道提交为 GPU 纹理，以便首屏不被屏外重资产阻塞。
32. 作为保障移动端防 OOM 稳定性的开发者，我希望解码后的资产纹理受可配置 LRU 内存预算管控，当超出预算或操作系统触发内存告警时自动回收不可见页面纹理，并在页面重新可见时无缝按需重建。
33. 作为结合 **Live Preview** 与大媒体资源的开发者，我希望 `LazyAsset` 在真机预览模式下与远端按需资产拉取自然打通，并预留对接 iOS On-Demand Resources 与 Android Play Asset Delivery 的只读资源包接缝，以便统一开发与生产资产加载心智。
34. 作为构建可扩展桌面/跨端应用的开发者，我希望在 **Plugin Manifest** 中为每个 **Plugin** 声明 `activation_events`（如某 **Extension Point** 首次渲染或某 **Action** 首次派发），应用冷启动仅解析轻量清单，等到首次命中触发点时再实例化插件沙箱并保持 Default-Deny **Capability** 校验，以便安装大量扩展也不拖慢启动速度。

## Implementation Decisions

### 1. Live Preview 协议加固与统一契约（ADR-0042）

- **统一 `.native()` 快照契约**：在 `ironside-core` 将此前分散在预览协议与移动端控制器中的两套原生控件快照结构合并为单一序列化 DTO，统一包含控件标识、逻辑布局矩形、裁剪矩形、圆角、强调色、暗黑标记、可见/遮挡状态、控件描述符与 `sync_revision`，使本地渲染与 **Live Preview** 端复用同一套控件同步逻辑与光标防回跳守卫。
- **矢量与位图资产真正去重**：升级 `ironside-devtools` 预览协议的帧构建与客户端状态机，在发送帧前将场景中的 **VectorGraphic** 绘制指令剥离为内容哈希引用（与位图 `ImageId` 一致）；**Preview Client** 维护有界 LRU 资产缓存，仅在缓存未命中时发起异步 `RequestAsset`，在收到资产后于提交 **GPU Renderer** 前完成场景水合还原。
- **传输安全、连接健康与零残留埋点**：
  - 局域网模式严格绑定探测到或 `--host` 指定的具体网卡 IP，`--usb` 模式强制绑定本机回环地址，仅在显式开启全网卡开关时才绑定通配地址；
  - 服务端强制校验 Token 非空与最小 128-bit 熵，并在 Windows 平台补齐系统级 CSPRNG（`BCryptGenRandom`），消除弱伪随机回退；
  - 补齐服务端与客户端周期性 `Ping`/`Pong` 心跳与读超时闲置断连（默认 5 秒心跳、15 秒剔除半开连接），并将 `Hello` 握手超时改为基于单调时钟截止时间判定；
  - 将预览服务端中直接调用的调试运行时函数全部替换为 `ironside-debug` 零残留宏（`debug_span!` / `debug_counter!`），覆盖序列化耗时、帧载荷大小、下行帧率与上行输入 RTT，同时严守 `ironside-debug` 零外部依赖；
  - 首期帧载荷继续采用 JSON 编码以便排障，保留协议头中的编解码能力协商字段供后续按实测需要平滑升级紧凑二进制编码。

### 2. 开发机长驻拓扑、热重载闭环与 CLI / MCP / Inspector 汇聚（ADR-0042）

- **共享内核 + 多视口无头运行器**：在 `ironside-ui` 扩展无头 **AppController** 的远程无本地 Surface 激活模式，补齐动态字号倍率与减弱动态效果透传，并接入位图纹理注册表的增量同步计划。单次开发会话共享一个 `KernelHandle`，每个已连 **Preview Client** 独立持有一个按自身 `ViewportMetrics` 布局的无头 **AppController**。同时引入运行时 `TargetPlatform` 布局上下文，将旗舰应用 `Daypulse` 中原编译期界面差异判断切换为读取 `TargetPlatform`，并补充可独立运行的 `daypulse` 示例。
- **业务进程 ↔ **Preview Relay** 全双工本机 IPC**：业务子进程与长驻 `is dev --qr` 进程之间复用长度前缀帧协议，经本机回环 TCP（随机端口 + 一次性本机 IPC Secret，经环境变量注入子进程）全双工通信，确保 macOS / Linux / Windows 三端异步双向一致。
- **稳定 `DiscoveryRegistry` 与调试/语义汇聚**：开放 `DebugModeGuard` 的实时事件缓冲访问接口。由长驻 **Preview Relay** 持有跨业务进程重编不变的本地发现注册项，在同一发现端点上同时服务两类请求：① `Debug Mode` 只读调试接口（自动汇入真机上报的 **Debug Event**，供 **Inspector** 消费）；② 透传至当前活跃业务子进程的 **Agent Kernel** MCP 语义能力（供 `is observe`、`is actions`、`is invoke` 与 `is mcp` 无缝使用），保持 `ironside-protocol` 零局域网二进制帧流耦合。
- **防抖文件监听、双层状态保活与 `--usb` 托管**：
  - 移除无效硬编码目标，为 `is dev --qr` 提供 `--package` / `--bin` / `--example` 显式目标选择；
  - 实现 150ms 防抖文件监听循环（过滤构建目录、版本控制与临时目录），串联 Level 1 资产/令牌热载、`--hotpatch` Level 2 热补丁与增量重编重启；重编期间保持移动端 TCP 连接并广播 `Rebuilding` 状态；
  - 在 `ironside-ui` 落地状态保活快照读写与重放逻辑：重启前原子落盘 **Action Log** 尾部与轻量 UI 瞬态（当前路由、主滚动偏移、输入框草稿），重启后先重放 **Action Log** 恢复 **Revision** 再还原瞬态；若因 **Action** Schema 变动导致重放失败，打印诊断告警并安全回退干净初始态，同时支持终端按键 `r` 与手机端悬浮菜单触发冷重置；
  - `--usb` 模式自动检测并托管 `iproxy`（iOS）或 `adb reverse`（Android）转发子进程并在会话退出时可靠回收，缺失工具时优雅退化为打印安装与手工指引。

### 3. 移动端通用 **Preview Client** 与生产零残留接缝（ADR-0042）

- **默认关闭的 `preview-client` 渲染接缝**：在 `ironside-ui` 新增默认关闭的可选特性 `preview-client`（不依赖 `ironside-devtools` 或 `ironside-debug`），导出独立于 57 符号生产稳定声明式 ABI 之外的极简 C-FFI（用于接收远端 **RenderScene**、上传远端 RGBA 位图与注册缓存矢量资产，并直接提交给本地 **GPU Renderer** 或可选 **Software Renderer**）。生产 Release 构建完全不编译该模块，继续满足 `bindgen --check` 零漂移与 `xtask audit` 零残留门禁。
- **通用壳形态与分阶段端侧落地**：
  - 主推独立轻量的通用 **Preview Client**（仅含硬件渲染器、目标平台 **Platform Embedder**、6 类 `.native()` 控件与扫码连接器，不含业务 Demo），同时保留在自定义业务开发壳 Debug 构建中可选复用的能力；
  - 一期完成 iOS **Preview Client** 端到端闭环（统一命名为 `IronsidePreviewClient`，接入远端场景渲染回调、暂停连接期本地空转循环、打通统一 `.native()` 控件渲染与 `sync_revision` 守卫、补齐软键盘 **IME**/键盘高度/滚动/原生控件事件转发、资产上传与端侧帧指标上报）；
  - 二期与三期复用同一帧协议与共享 Rust `preview-client` 接缝，依次补齐 Android 与 HarmonyOS 的 Debug-only 通用 **Preview Client** 及权限隔离清单。

### 4. 框架层与业务工程编译期 **Platform Slice** 裁剪及审计（ADR-0043）

- **框架层特性化与 `target_os` 硬隔离**：
  - 将 `ironside-ui` 中的 `ironside-render-terminal`、`ironside-render-software`、`ironside-plugins`、`ironside-protocol`、桌面自动更新、`mobile_bridge`、`app_controller` 与内置演示模块全部改为可选 Cargo Feature；桌面默认组合保留常用桌面开发能力，移动端构建脚本在 Release 下仅开启最小核心集合（硬件渲染器 + 移动桥接 + 位图解码），将 **Software Renderer**、协议层与插件层设为按需显式开启；
  - 在 `ironside-platform` 中将桌面服务、桌面自动更新、拖放、窗口控制、8 大桌面 OS 能力实现与桌面 **Native View Island** 后端严格限定于对应桌面 `target_os` 编译（跨平台测试用假实现仅在测试配置下编入）；
  - 在 `ironside-render-gpu` 中将 Android 与 HarmonyOS 的系统字体探测分别按 `target_os = "android"` 与 `target_os = "harmonyos"` 门控（对齐既有的 iOS `target_os = "ios"` 光栅回退）；
  - 在 `ironside-ui` 移动桥接中将 Android 与 HarmonyOS 专属触控码映射分别按目标操作系统隔离，桌面构建不编入移动桥接层。
- **业务工程脚手架与目标独占打包**：
  - 升级 `is new --template six-platform` 为官方标准单包 **Platform Slice** 模板：共享业务核心放置于独立目录、各平台专属原生实现按操作系统分文件并以 `#[cfg(target_os = "...")]` 门控、三方原生依赖按目标条件依赖段独立声明，并在文档与模板中清晰区分编译期 SDK 边界与运行期 `TargetPlatform` 布局上下文，同时提供演进至多包 Workspace 的结构说明；
  - 强化 `is package --target <target>`，保证仅编译单一目标 Rust triple，仅打包该目标对应的原生底座与平台资源目录。
- **六端零串台 CI 硬门禁**：在 `ironside-xtask` 的 `audit` 流水线中新增跨平台泄漏审计，针对六大原生生产目标校验依赖树与 Release 产物符号，确保任意单端构建零其他平台代码、依赖与权限残留。

### 5. 纯原生 AOT 运行期三大按需懒加载原语（ADR-0043）

- **Lazy Route（`ironside-widget`）**：在声明式导航堆栈与 `RouterView` 中引入按路径注册惰性工厂的路由项定义与 `UnmountPolicy`（默认 `DestroyOnPop`，可选 `KeepAlive`）。路由未命中时不执行工厂闭包、不创建 **Scope** 或响应式节点、不构建 **Widget Tree**；路由出栈时按策略立即销毁 **Scope** 并触发清理回调，或保留实例以支撑主 Tab 快速切换。
- **`LazyAsset` 异步解码与内存预算（`ironside-engine` + `ironside-render-gpu`）**：引入轻量延迟资产句柄与有界 LRU 纹理预算控制器。资产在组件首次进入视口或目标 **Lazy Route** 挂载时才发起后台异步解码，经 UI 线程消息通道注册并上传纹理；超出内存预算或收到系统内存告警时自动释放不可见页面的解码纹理并保留轻量句柄，重新可见时按需重建；与 **Live Preview** 的按需资产请求协议对齐，并定义只读按需资源包加载 trait 接缝以适配 iOS On-Demand Resources 与 Android Play Asset Delivery。
- **Plugin 按需激活（`ironside-plugins`）**：扩展 **Plugin Manifest** 增加声明式 `activation_events`（覆盖指定 **Extension Point** 首次渲染与指定 **Action** 首次派发）。宿主启动阶段仅解析与校验清单元数据，直至首个激活事件命中时才实例化 Wasmtime 沙箱或宿主扩展，全程维持既有 Default-Deny **Capability** 约束。

## Testing Decisions

- **测试原则**：严格围绕跨模块公开边界验证外部可观测行为（协议握手、帧往返等价、资产去重、多视口布局同步、重编不断连与状态恢复、MCP/Inspector 观测连续性、六端编译依赖树与符号零串台、运行期惰性创建与内存回收），不断言内部锁结构、后台线程布局或私有状态字段。
- **接缝 1 — `Live Preview` 端到端会话与渲染接缝（主接缝）**：在 `ironside-devtools`、`ironside-ui` 与 `ironside-cli` 集成测试中启动真实 **Preview Relay**（绑定回环随机端口）、真实回环 TCP IPC、真实无头 **AppController** / **KernelApp**、真实 TCP **Preview Client**、`preview-client` 特性 C-FFI（提交至真实无头 **GPU Renderer** / **Software Renderer**）以及真实 `DiscoveryRegistry` / `LocalAttachSession`，覆盖：Token 鉴权与网卡绑定、多设备异构视口与 `TargetPlatform` 共享内核渲染、位图与 **VectorGraphic** 哈希真剥离及单次缓存命中、高频输入合并与统一 `.native()` DTO `sync_revision` 光标防回跳、心跳超时剔除半开连接、模拟业务子进程退出重启期间 TCP 不断连 + **Action Log**/瞬态 UI 双层恢复 + Schema 变更回退、重启前后 `Inspector` 与 MCP 持续观测语义树及真机 **Debug Event**；同时复用 CLI 工具链适配器接缝验证二维码可逆解码与 `--usb` 自动转发/降级行为，复用移动端 ABI 自检与 `iphoneos` SDK `swiftc -typecheck`（Debug/Release 双模式）守卫 iOS 壳体编译。
- **接缝 2 — 六端按平台裁剪与打包审计接缝**：直接通过 `xtask audit`（执行真实 `cargo tree --target`、Release 清单与产物符号扫描）、`is new --template six-platform` 脚手架编译测试以及 `is package --dry-run` 验证六端零跨平台依赖、零他端符号与零预览/调试残留。
- **接缝 3 — 纯原生运行期懒加载行为接缝**：直接通过 `ironside-testing` 的 `TestHarness` 与 `ironside-plugins` 公开宿主接口断言：**Lazy Route** 未导航前零工厂触发与零 **Scope** 分配及 `DestroyOnPop` / `KeepAlive` 行为；`LazyAsset` 视口外零解码上传、进入视口异步上屏及超预算/内存告警回收与重建；**Plugin** 冷启动零沙箱实例化及首次命中 `activation_events` 精准激活。
- **测试先例**：延续仓库既有的本地持久化流附着端到端测试（`LocalAttachSession` + `InspectorRpcState`）、无头 `TestHarness` 语义与像素测试、CLI `dev`/`new` 命令测试以及 `ironside-xtask` 发布零残留审计测试。

## Out of Scope

- 不支持向移动端下发 JS、Lua 或任何脚本代码，不引入 WebView 渲染容器。
- 不支持在移动端从网络动态下载并执行未签名的原生 ARM64 `.dylib` / `.so` 机器码实现运行期代码分包。
- 不包含基于 `wasm32-wasip2` 的移动端离线业务沙箱预览执行模式。
- 不包含公网中继打洞（Cloud Tunnel / NAT 穿透），仅支持同局域网直连与 USB 本机有线转发。
- 不支持在通用 **Preview Client** 中动态运行业务工程自定义的 Swift / Kotlin / ArkTS 原生桥接代码（命中时指引回退至 `is run` 自定义构建）。
- 不包含紧凑二进制帧编码的压缩实现（本规格保持 Phase 1 JSON 编码并预留协议协商位，待真机实测带宽瓶颈后按需开启）。
- 不包含向 App Store / Google Play / 华为应用市场提审上架通用 **Preview Client** 的商店运营流程，亦不包含 iOS On-Demand Resources / Android Play Asset Delivery 的云端 CDN 分发实现（本规格仅提供本地只读资源包加载接缝）。

## Further Notes

- 关联已采纳架构决策：ADR-0019（`Debug Mode` 与零依赖 `ironside-debug`）、ADR-0024 / ADR-0026（纯原生六端与零 WebView 红线）、ADR-0029（1-slot 合并渲染与软件回退）、ADR-0030（声明式跨语言 ABI）、ADR-0034（`is dev` 与 `Action Log` 状态保活）、ADR-0038（两级热重载与 `is new` 脚手架）、ADR-0041（统一 `.native()` 原生控件与 6+1 模块化 iOS 底座）、ADR-0042（**Live Preview** 定稿）、ADR-0043（**Platform Slice** 裁剪与运行期懒加载定稿）。
- 仓库中早期提案草稿 `.scratch/qr-mobile-live-preview/spec.md` 予以保留作历史归档，后续实施与 Ticket 拆分均以本规格 `.scratch/live-preview-and-target-pruning/spec.md` 为唯一准绳。
