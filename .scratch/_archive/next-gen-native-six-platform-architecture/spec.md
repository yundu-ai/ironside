# Spec: 下一代纯原生六端渲染架构、声明式跨语言 ABI、零拷贝媒体与桌面自动更新闭环

Status: ready-for-agent

关联决策：ADR-0028、ADR-0029、ADR-0030、ADR-0031（延续 ADR-0004、ADR-0011、ADR-0013、ADR-0021、ADR-0023、ADR-0024、ADR-0025、ADR-0026、ADR-0027）。术语遵循 `GLOSSARY.md`（含 **Native Atom**）。

## Problem Statement

在完成纯原生六端边界锁死（生产零 WebView / 零浏览器 DOM）、桌面三端系统集成原生化与物理 **iPhone 17 Pro (`iPhone18,1`, iOS 27.2.1)** 首次真机 Metal 实测（单帧 `62.17 µs`、0 Hangs/0 Hitches、原生 `PingFangUI` 简体中文）后，Ironside 已跨过“能跑且不崩”的起步门槛。然而面向六大原生生产平台（**Windows / macOS / Linux / Android / iOS / HarmonyOS**）走向大型商业应用与高可用工程标准，当前仍存在四类深水区结构性短板：

1. **Android 与 HarmonyOS 尚未走完真实上机闭环**：两端仍停留在 `Scaffold`，缺少完整可编译安装的多模块工程模板（Android 缺失根工程与库/应用分离、HarmonyOS 缺失完整 DevEco 工程与一键脚本）、系统 CJK 字体内存映射发现、四类已由 iOS 真机暴露的视觉/交互不变量落地以及真机/模拟器实证验收。
2. **渲染管线仍与 UI 线程强耦合且缺乏软件兜底**：响应式重建、Taffy 布局、场景构建、WGSL 管线编译与 GPU 帧提交全部挤在单 UI 线程顺序执行，冷启动无持久化着色器管线缓存；同时缺少生产级纯 CPU **Software Renderer** 兜底后端与帧间局部脏矩形差分，一旦处于无 GPU 虚拟机、远程桌面或不可恢复 `DeviceLost` 环境即无法可靠出图。
3. **跨语言桥接依赖 1300+ 行手工 C 胶水难以扩展**：当前 47 个 C-FFI 符号已演化出多份手工同步的 C 头文件、JNI C 代码、N-API C 代码与 Swift/Kotlin/ArkTS 解析样板，继续扩展硬件能力、双向无障碍与媒体接口时手工维护成本高且易引入编码崩溃、指针越界与引用泄漏。
4. **缺少硬件零拷贝媒体与桌面安全自动更新闭环**：媒体管线目前仅内置 CPU 彩条模拟与 RGBA8 拷贝上传，高分高帧率视频带宽与功耗代价过高；桌面打包虽已产出 `.app`/`.dmg`/`.msi`/`.AppImage`/`.deb`，但缺少带密码学验签、**Approval** 协同与自动回滚的应用内安全自动更新闭环。

## Solution

围绕纯原生六端宪法，交付一套覆盖「渲染引擎代差升级 → 声明式跨语言 ABI 自动化 → Android/HarmonyOS 真实上机闭环 → 零拷贝硬件媒体与桌面安全自动更新」的四支柱生产架构升级：

1. **独立渲染提交线程、持久化管线缓存、局部脏区与纯 CPU `SoftwareRenderer` 回退（ADR-0029）**：将 **RenderScene** 封装为不可变 `Arc<RenderScene>` 快照，经由单槽最新帧合并邮箱交付专用渲染提交线程编码并呈现（保留无头同步路径与后台同步屏障）；落地版本化磁盘 `PipelineCache` 加速冷启动；新增遵循五层架构的纯 Rust `tiny-skia` 生产级 **Software Renderer**（覆盖完整绘制原语、自动 GPU 降级及基于帧间包围盒差分的局部脏矩形重绘）。
2. **分层双轨声明式跨语言 ABI 代码生成（ADR-0030）**：保留约 10–15 个 120Hz 高频热路径极薄零分配 C-ABI（并用 header-only `__counted_by` 条件宏加固指针与长度配对）；将所有控制面、语义树、**IME** 上下文、无障碍、**Approval**、媒体与硬件能力接口收敛至 Rust 单一真源，经编译期代码生成自动产出强类型、标准 UTF-8、RAII 内存安全的 Swift、Kotlin 与 ArkTS 绑定，并由 CI 强制执行零漂移门禁。
3. **Android 与 HarmonyOS 真实上机与系统字体闭环（ADR-0028）**：补齐 Android（多模块 Gradle APK/AAR + CI NDK 编译 + `NotoSansCJK`/`Roboto` 内存映射 + Edge-to-Edge 安全区与 `InputConnection`）与 HarmonyOS（完整 DevEco HAP/HAR 模板 + 一键交叉构建脚本 + `HarmonyOS_Sans_SC` 内存映射 + `@kit.IMEKit`）的纯原生零 WebView 链路，固化四类移动端实机不变量与 6 项真机/模拟器晋升门禁。
4. **六端零拷贝硬件媒体与桌面三端安全自动更新（ADR-0031）**：在 **GPU Renderer** 内部封装受控 `ExternalTextureHandle` 零拷贝外部硬件纹理导入（覆盖 `IOSurface`、`DXGI`、`DMA-BUF`、`AHardwareBuffer`、`OH_NativeBuffer`）及 `NV12`/`P010` YUV → 线性 sRGB 片元着色器，保留安全 RGBA8 回退与 **MediaTrack** 语义协议；在桌面三端落地 `AppUpdater`（HTTPS + 应用内置公钥 Ed25519 验签 + SHA-256 + 原子替换与首启失败自动回滚），原生融入 **Agent Kernel** 的 **Capability**、**Approval** 与 **EditLease** 治理，并由发版工具链统一产出带签名的 `latest.json` 更新清单。

## User Stories

### 渲染线程解耦、管线缓存、脏区差分与纯 CPU `SoftwareRenderer`（ADR-0029）

1. 作为高刷桌面或移动端用户，当应用后台正在重算大表格或复杂业务逻辑时，我希望输入事件分发与 120Hz 滚动/提交节奏不被 GPU 驱动同步阻塞，以便获得持续跟手的交互体验。
2. 作为冷启动敏感的移动端与桌面端用户，我希望应用二次及后续冷启动自动复用落盘的 GPU 着色器管线缓存，以便大幅缩短首帧等待与消除着色器编译卡顿。
3. 作为运维工程师，当用户设备升级了显卡驱动或磁盘上的管线缓存文件意外损坏时，我希望渲染器静默丢弃旧缓存并无崩溃地重建管线，以便避免任何启动闪退。
4. 作为运行在无 GPU 云桌面、远程 RDP、老旧虚拟机或容器化环境中的桌面用户，当 **GPU Renderer** 初始化失败或遭遇不可恢复的 `DeviceLost` 时，我希望应用自动降级至内置纯 CPU **Software Renderer** 正常渲染文字、圆角、边框、阴影、渐变、图片与矢量，而不是黑屏、白屏或直接退出。
5. 作为在纯 CPU 软件回退模式下使用代码编辑器或日志工具的用户，当界面仅发生光标闪烁或单行状态更新时，我希望渲染器仅重绘受影响的局部脏矩形区域而非全屏重栅化，以便显著降低 CPU 占用与设备发热。
6. 作为移动端用户，当我将应用切换至后台或锁屏时，我希望 UI 线程通过同步屏障等待独立渲染线程安全完成在途命令并彻底释放 **Surface** 后再挂起，以便杜绝后台 GPU 提交触发系统强制杀进程崩溃。
7. 作为框架测试工程师，我希望无头像素测试与只读截帧工具继续支持确定性同步渲染入口，以便在不引入线程竞态的前提下精准比对 **GPU Renderer** 与 **Software Renderer** 的像素输出。

### 声明式单一真源跨语言 ABI 代码生成（ADR-0030）

8. 作为 Ironside 跨端核心维护者，我希望只需在 Rust 单一真源中定义控制面、**IME**、无障碍、**Approval** 与原生能力接口，即可通过统一命令自动生成 iOS Swift、Android Kotlin 与 HarmonyOS ArkTS 的强类型绑定，不再手工同步维护四份 C/JNI/N-API 胶水文件。
9. 作为移动应用开发者，我希望 120Hz 每帧渲染、多指触控、安全区更新与后台生命周期等高频热路径继续保持零分配、零序列化的极薄 C-ABI，以便在 ProMotion 高刷设备上维持亚毫秒级桥接开销。
10. 作为安全审计工程师，我希望保留的 C-ABI 头文件对所有成对出现的缓冲区指针与长度参数附带兼容标准 C11 的 `__counted_by` 边界注解，以便在 Apple Clang 静态检查与 bounds-safety 审计中提前拦截越界风险。
11. 作为 Android 端用户，当我在输入框或审批原因中输入包含 4 字节 Emoji 或生僻汉字的文本时，我希望自动生成的跨语言字符串绑定始终采用标准 UTF-8 字节缓冲传输，彻底消除 Android JNI Modified UTF-8 引发的 CheckJNI 崩溃。
12. 作为 iOS 与 Android 宿主开发者，我希望所有跨语言对象句柄、字符串与回调令牌由生成绑定的 RAII 机制自动回收，不再需要手工编写 `ironside_string_free` 或 `Unmanaged` 引用配对代码。
13. 作为 CI 治理维护者，我希望在每次提交时自动执行绑定零漂移校验，一旦 Rust 真源变更而未同步刷新三端生成绑定立即阻断合入，以便保证跨语言契约长期 100% 一致。

### Android 与 HarmonyOS 真实上机闭环（ADR-0028）

14. 作为 Android 应用开发者，我希望直接打开或构建包含独立 `app` 演示模块与可复用 `ironside-shell` 库模块的完整多模块 Gradle 工程，通过一键脚本产出零 `winit`、零 Web DOM 依赖的 `APK` 与 `AAR` 产物。
15. 作为 Android 中文用户，当我打开 Ironside 应用时，我希望渲染器自动通过内存映射加载系统自带的 `NotoSansCJK`、`Roboto` 与 `NotoColorEmoji` 字体，使全部简体中文、英文、符号与 Emoji 清晰呈现且不占用额外数十 MB 堆内存与安装包体积。
16. 作为 Android 全面屏/挖孔屏用户，我希望应用支持 Edge-to-Edge 四向安全区避让并将主题画布底色无缝铺满状态栏与手势导航条区域，且在切换系统深浅色模式时界面实时同步刷新。
17. 作为 Android 手机用户，我希望启动首帧不自动弹起软键盘遮挡半屏，仅在点击输入框时拉起软键盘；使用 Gboard、搜狗等主流中文键盘时能正常完成联想、滑行纠错、Emoji 输入、选区删除与光标锚定。
18. 作为 Android 视觉障碍用户，当我开启 TalkBack 后，我希望能够完整遍历由 **Semantic Tree** 投影的无障碍节点并触发点击、开关与审批操作，且操作经由 **Agent Kernel** 留下完整 **Action Log**。
19. 作为 HarmonyOS 开发者，我希望通过标准 DevEco 工程模板与一键构建脚本产出零 `winit`、零 Web DOM 依赖的 `HAP` 与 `HAR` 产物，并在 `XComponent` 表面重建、前后台切换与旋转中稳定渲染 `OHNativeWindow` 原生画面。
20. 作为 HarmonyOS 中文用户，我希望系统自动通过内存映射加载 `HarmonyOS_Sans_SC` 等系统字体确保简体中文零豆腐块，并在 `@kit.IMEKit` 软键盘中输入中文时获得准确的 UTF-8 字节预编辑与光标位置锚定。
21. 作为项目发布负责人，我希望 Android 与 HarmonyOS 严格按与 iOS 对等的 6 项真机/模拟器验收门禁（区分 `Partial` 与 `Verified`）推进并在能力矩阵中诚实披露，不凭空虚报跨端成熟度。

### 六端零拷贝硬件媒体与桌面三端安全自动更新（ADR-0031）

22. 作为在桌面或移动端播放高清/4K 视频的用户，我希望硬件解码器产出的视频帧经由各平台原生硬件表面（`IOSurface`、`DXGI`、`DMA-BUF`、`AHardwareBuffer`、`OH_NativeBuffer`）零拷贝导入 **GPU Renderer** 并直接在片元着色器中将 `NV12` / `P010` 转换为线性 sRGB，以便流畅播放同时显著降低内存带宽与设备发热。
23. 作为 UI 设计师与业务开发者，我希望硬件零拷贝视频帧作为 **RenderScene** 一等公民与圆角裁剪、阴影、组透明度及上层浮层弹窗无缝混合合成，不受原生视频控件 Z-Order 穿透遮挡。
24. 作为使用 AI Agent 或 **Terminal Renderer** 的用户，我希望媒体节点继续完整保留带时间戳的 **MediaTrack**（字幕、章节、音频描述）语义真相源，使无头环境与终端用户无需解码视频画面即可理解并检索媒体内容。
25. 作为运行在无硬件零拷贝扩展环境或 **Software Renderer** 下的用户，我希望媒体管线自动降级至标准 RGBA8 帧上传或离线语义摘要，保证播放控制与界面零崩溃。
26. 作为 Windows、macOS 与 Linux 桌面端最终用户，我希望应用支持安全可靠的自动更新：后台经 HTTPS 检查并下载新版，通过内置公钥强验 Ed25519 签名与 SHA-256 校验和后，在获得我的明确确认时再执行原子替换并重启；若新版本首次启动失败，系统能自动回滚至上一个健康版本。
27. 作为正在输入框中撰写长文的桌面用户，我希望自动更新在检测到活跃 **EditLease** 时不会擅自打断或强行重启，而是按 **Agent Kernel** 的 **Capability** 与 **Approval** 机制挂起待确认，并在 **Action Log** 中留痕审计。
28. 作为桌面应用发布者，我希望发布与打包 CLI 一键生成带 Ed25519 分离签名与校验和的 `latest.json` 更新清单，且兼容 macOS App Sandbox（上架商店时通过编译期特性关闭自更新器）与 Linux 系统包管理器只读提示模式。

## Implementation Decisions

### 1. 独立渲染提交线程、管线缓存、脏区差分与纯 CPU `SoftwareRenderer`（ADR-0029）

- **不可变 `RenderScene` 快照与单槽合并邮箱**：
  - 在 `ironside-render-gpu` 与 `ironside-ui` 之间引入不可变 `Arc<RenderScene>` 帧提交契约与单槽最新帧合并邮箱（Conflating Mailbox），使专用渲染提交线程独占图形设备、命令队列、**Surface**、缓冲池、字形图集与纹理缓存；
  - 当渲染线程正忙于编码或等待 VSync 时，新到达的帧原子替换槽内旧帧并记录丢弃计数（供调试与性能观测），确保输入延迟有界；
  - 为窗口 Resize、移动端切后台（`onBackground` / `surfaceDestroyed`）与无头像素回读提供显式同步屏障命令，保证在途 GPU 提交完全结束并安全释放 **Surface** 后再返回操作系统回调；同时保留单线程同步渲染模式服务无头集成测试与只读截帧诊断。
- **持久化 `PipelineCache`**：
  - 在 `ironside-render-gpu` 初始化管线时接入基于 `wgpu::PipelineCache` 的可选持久化磁盘缓存，按适配器厂商/设备标识、驱动版本指纹、表面像素格式、MSAA 采样级别、WGSL 源码内容哈希与框架版本生成版本化缓存键，存储于各平台标准应用缓存目录；
  - 缓存读取失败、校验不匹配或后端不支持 `PipelineCache` 时自动静默回退至正常编译并原子回写新缓存，严禁因缓存损坏引发启动失败。
- **生产级纯 CPU `SoftwareRenderer` 与自动降级**：
  - 新增严格遵守第 4 层零横向依赖红线的纯 CPU 软件光栅化渲染模块或 crate（**Software Renderer**，消费统一 **RenderScene**，基于纯 Rust `tiny-skia` 与复用文本排版/光栅化接缝，不向 `ironside-core` 泄漏任何实现类型）；
  - 完整支持矩形、独立四角圆角、实线/虚线/双线边框、线性/径向渐变、投影、离屏组透明度层、嵌套圆角裁剪、RGBA8 位图采样、矢量路径填充与抗锯齿文本，毛玻璃按能力矩阵采用降采样近似或半透明磨砂底色降级；
  - 在桌面与无头宿主中引入显式后端协商与回退策略：GPU 适配器不可用或运行期连续遭遇不可恢复 `DeviceLost` 时自动切换至 **Software Renderer** 并上报结构化事件，保障应用永不黑屏。
- **帧间 `RenderScene` 局部脏区差分**：
  - 在引擎/渲染公共层提供帧间绘制指令包围盒差分算法，产出最多 8 个合并后的脏矩形（超限自动退化为全屏脏区）；
  - **Software Renderer** 默认按脏矩形裁剪清除、仅光栅化相交图元并仅提交受影响像素区域；为 **GPU Renderer** 预留增量呈现脏区接口。

### 2. 声明式单一真源跨语言 ABI 代码生成（ADR-0030）

- **层 A / 层 B 双轨边界确立**：
  - **层 A（高频渲染与输入热路径）**：冻结并维持约 10–15 个零分配、纯标量/裸表面指针 C-ABI 入口（覆盖表面挂载/重建、尺寸缩放、帧渲染、时钟步进、下次截止时间查询、多指触控、四向安全区、前后台挂起与句柄销毁）；在 C 桥接头文件为所有 `(const uint8_t *ptr, size_t len)` 成对参数添加兼容标准 C11 的 header-only `__counted_by` 边界宏注解；
  - **层 B（控制面、业务装配、IME、A11y、Approval、媒体与硬件能力）**：禁止再手工扩写 JNI / N-API C 胶水函数，所有控制面接口与强类型 DTO 统一收敛至第 5 层 Rust 单一真源接口定义。
- **自动化三端绑定生成与迁移**：
  - 在第 5 层工具与桥接域引入声明式跨语言绑定生成流程（iOS Swift 与 Android Kotlin 遵循 `uniffi` 强类型绑定规范，HarmonyOS ArkTS 遵循 `ohos-rs`/N-API 派生或统一 `xtask bindgen` 元数据代码生成），统一导出类型安全的结构体、枚举、错误类型、标准 UTF-8 跨界字符串传输与 RAII 对象/回调句柄管理；
  - 分阶段将现有控制面 C-FFI（通用业务工厂、双向 **IME** 快照与上下文、无障碍快照与动作、**Approval** 列表与裁决、调试快照与系统视觉偏好）迁移至声明式生成绑定，逐步清退手工重复的 JNI 与 N-API 胶水代码；
  - 在 `ironside-xtask` 新增 `bindgen` 校验子命令并纳入 CI，确保生成绑定与 Rust 单一真源零漂移，且第 1–4 层可发布 core crate 依赖树零污染。

### 3. Android 与 HarmonyOS 真实上机闭环（ADR-0028）

- **双端系统字体内存映射发现**：
  - 在 `ironside-render-gpu` 为 Android 目标实现系统字体发现与回退链解析（内存映射加载 `Roboto`、`NotoSansCJK`、`NotoColorEmoji` 等系统字体，结合系统字体配置优先保障 `zh-Hans` 简体中文与 Emoji 零豆腐块）；
  - 为 HarmonyOS 目标实现系统字体发现（内存映射加载 `HarmonyOS_Sans_SC`、`HarmonyOS_Sans`、`NotoSansCJK` 等系统字体），两端均避免数十 MB 字体字节堆拷贝。
- **Android 多模块工程与 CI 编译闭环**：
  - 完善 Android 宿主工程拓扑，补齐根级 Gradle 配置，分离可运行的演示应用模块与可复用的 `ironside-shell` 库模块，使一键构建脚本能够同时产出零 `winit`、零 Web DOM 的 `APK` 与 `AAR`；
  - 在 Android 宿主完整落地四类实机不变量：Edge-to-Edge 四向安全区与全视口底色衔接、深浅色外观实时联动 `ThemeMode::System`、启动首帧禁弹软键盘与聚焦受控显隐、Emoji 安全 UTF-8/UTF-16 编解码及光标锚点上报；
  - 在 CI 中新增 Android NDK + Gradle 编译门禁作业（交叉构建原生共享库、JNI C11 `-Werror` 检查与 Gradle 构建验证）。
- **HarmonyOS 完整工程与构建脚本**：
  - 补齐标准 DevEco HAP/HAR 工程配置与一键交叉编译脚本，对齐 `XComponent` / `OHNativeWindow` 生命周期、四类实机不变量、UTF-8 字节偏移精确转换的 `@kit.IMEKit` 桥接与 ArkUI 无障碍树映射；
  - 严格遵守与 iOS 对等的 6 项真机/模拟器验收标准（区分 `Partial` 与 `Verified`）。

### 4. 六端零拷贝硬件媒体管线与桌面三端安全自动更新（ADR-0031）

- **GPU 零拷贝外部硬件纹理与 YUV 着色器**：
  - 在 `ironside-render-gpu` 新增受控外部硬件纹理导入抽象（`ExternalTextureHandle` 与按提交完成安全释放的平台引用计数守卫），内部经由原生图形后端互操作对接六大平台硬件缓冲区（macOS/iOS `IOSurface`、Windows DXGI Shared Handle、Linux `DMA-BUF`、Android `AHardwareBuffer`、HarmonyOS `OH_NativeBuffer`），严禁向公共 API 泄漏 `wgpu` 或平台专属句柄类型；
  - 新增双平面 `NV12`（8-bit）与 `P010`（10-bit）片元采样着色器，按 BT.709 / BT.2020 色彩矩阵在着色器阶段直接转入线性 sRGB 并复用统一圆角裁剪、阴影与组透明度管线；
  - 保持核心零重媒体依赖，所有平台硬件解码实现归属独立可选 Provider 扩展；当运行环境不支持零拷贝或处于 **Software Renderer** 时自动降级至 RGBA8 上传与 **MediaTrack** 离线语义。
- **桌面三端安全签名自动更新闭环**：
  - 在平台/门面层确立平台无关的 `AppUpdater` 协议与标准 `latest.json` 更新清单契约，强制要求 HTTPS 传输、应用内置公钥 Ed25519 分离签名强校验、SHA-256 完整性校验、隔离暂存下载、重启原子替换与首启健康检查失败自动回滚；
  - 将检查、下载与重启应用接入 **Agent Kernel** 的 **Capability** 策略与 **Approval** 状态机，尊重活跃 **EditLease** 并在 **Action Log** 中完整记录审计轨迹；
  - 针对三端适配各自合规分发形态：macOS 支持已公证增量包替换并在 App Sandbox 商店构建中通过编译期特性关闭自更新、Windows 支持签名增量补丁或静默安装器升级、Linux 支持 AppImage 块级差分与系统包只读检测提示；
  - 扩展 `ironside-xtask` 打包与发版子命令一键产出经 Ed25519 签名的更新清单，并持续强制执行零 Web DOM 与零 Debug 残留审计。

## Testing Decisions

### 什么是好测试

- **仅通过公开协议、跨端产物与可观察行为断言，不耦合内部私有状态**：断言涵盖像素渲染输出、帧丢弃与屏障行为、生成绑定往返正确性、验签拒绝路径、回滚恢复状态、编译器门禁以及真实模拟器/真机端到端表现。
- **零假绿、诚实分级**：凡需真实 GPU 驱动、外部 SDK 编译器或真机硬件验证的能力，一律通过对应驱动/编译器/设备直接实测，缺失外部设备或 SDK 时在能力矩阵中诚实保持未晋升状态。

### 五条高层测试接缝（用户已确认）

1. **接缝 1 — 渲染管线、独立渲染线程、管线缓存与 `SoftwareRenderer` 跨后端等价接缝（复用 `ironside-render-gpu` `cross_driver_golden` + `Renderer` trait 边界）**：
   - 使用同一组确定性 `Arc<RenderScene>` 场景，验证独立渲染线程 1-slot 合并邮箱在高并发高频提交下不积压旧帧且同步屏障在后台挂起前 100% 排空在途提交；验证磁盘 `PipelineCache` 冷/热启动命中与损坏缓存自愈；验证内置纯 CPU **Software Renderer** 与 **GPU Renderer** 在圆角、渐变、阴影、裁剪、位图、矢量与中英文文本上满足像素黄金基线容差，且脏矩形差分重绘与全屏重绘像素逐字节一致、无 GPU 时自动降级出图。
   - 既有先例：`ironside-render-gpu` 现有的 `cross_driver_golden`、`pool_and_roi_blur` 与 `surface_and_hidpi` 集成测试。
2. **接缝 2 — 声明式跨语言 ABI 代码生成与零漂移门禁接缝（复用 `ironside-xtask` 门禁 + `check-mobile-env` + `mobile_safe_area_and_ffi` 集成测试）**：
   - 验证层 A 热路径 C 头文件在开启 `__counted_by` 注解宏下通过 C11 `-Wall -Wextra -Werror` 与 Apple Clang 检查；验证层 B 自动生成的 Swift / Kotlin / ArkTS 绑定经 `xtask bindgen --check` 与 Rust 单一真源零漂移，并在端到端契约测试中验证 4 字节 Emoji 往返、复杂 IME/A11y/Approval DTO、并发回调与 RAII 零泄漏回收。
   - 既有先例：`ironside-ui` 现有移动端 C-FFI/安全区/输入集成测试、`ironside-xtask` 分层与残留守卫测试以及移动环境校验脚本。
3. **接缝 3 — 零拷贝硬件媒体管线与 YUV 着色器回退接缝（复用 `ironside-render-gpu` 无头像素测试 + `media_and_vector_providers_e2e` 集成测试）**：
   - 验证 `ExternalTextureHandle` 外部纹理导入与 GPU 提交完成后的引用计数释放回调精确触发一次且无泄漏；验证双平面 `NV12` 与 `P010` 测试帧经片元着色器转线性 sRGB 后与参考 RGB 像素一致，且完整遵守圆角裁剪与组透明度隔离；验证在不支持零拷贝的后端与 **Software Renderer** 上无缝回退 RGBA8 上传，且 **MediaTrack** 字幕/章节语义在无头与 **Terminal Renderer** 下保持一致。
   - 既有先例：`ironside-ui` 现有的 `media_and_vector_providers_e2e` 与 `ironside-render-gpu` 的 `headless_vector_and_image` 集成测试。
4. **接缝 4 — 桌面三端安全自动更新与发版门禁接缝（复用 `ironside-xtask` `release`/`package` 门禁 + `AppUpdater` 端到端离线模拟测试）**：
   - 通过本地受控更新源模拟完整生命周期：验证 `xtask` 产出的 `latest.json` 与 Ed25519 签名可通过 `AppUpdater` 校验；验证明文 HTTP、篡改清单、错误公钥、损坏 SHA-256 载荷全部被强拦截并清理暂存文件；验证存在活跃 **EditLease** 时更新重启被安全延迟并经由 **Approval** 确认后写入 **Action Log**；验证模拟新版本首启健康检查失败后自动原子回滚至上一版本；验证更新产物持续通过零 Web DOM 与零 Debug 残留门禁。
   - 既有先例：`ironside-xtask` 现有的打包、签名与零残留审计测试，以及 `ironside-kernel` 的 **Approval** / **EditLease** 集成测试。
5. **接缝 5 — Android & HarmonyOS 真实构建与模拟器/真机上机验收接缝（复用 `build-android` / 新增 `build-harmonyos` + CI NDK/Gradle 编译 + 真机/模拟器验收）**：
   - 验证 Android 多模块 Gradle 工程在 CI 中完成零 `winit`、零 Web DOM 交叉编译、JNI 检查与 `APK`/`AAR` 打包，在 Android Emulator / 真机上完成亮/暗双模式视觉截屏（确认 `NotoSansCJK` 零中文豆腐块、四向安全区铺底、首帧不弹键盘）、`dumpsys gfxinfo` 帧率/静态零空转、主流中文输入法、TalkBack 遍历与切后台恢复 6 项实证；
   - 验证 HarmonyOS 工程通过 `build-harmonyos` 交叉构建与 N-API 校验，在具备 DevEco / 鸿蒙真机环境后完成对等 6 项验收，并严格作为 `FEATURE_MATRIX.md` 由 `Scaffold` 晋升 `Partial` / `Verified` 的唯一依据。
   - 既有先例：已在物理 iPhone 17 Pro 与 iOS Simulator 跑通的 `build-ios`、`xctrace` 与双模式像素截屏验收闭环。

## Out of Scope

- 不在本规格内实现「类 Web DOM / HTML-like 前端语法 → AOT 编译降低为各平台 **Native Atom**」的独立编译器前端（已在 ADR-0026 定界，留待下一阶段立项）。
- 不在本规格内引入任何 Web 浏览器生产运行目标、WebView 主渲染承载或运行时 HTML/CSS/DOM 引擎。
- 不在本规格内将 FFmpeg、GStreamer 或平台专有编解码库设为任何核心 crate 的默认必选依赖（仅建立零拷贝硬件纹理管线与可选 Provider 扩展契约及参考适配器）。
- 不在本规格内引入跨进程独立 GPU 合成器进程（沿用 ADR-0029 同进程独立渲染提交线程设计）或复杂的多核瓦片化 CPU 光栅器。
- 不在本规格内实现移动端应用商店外热更新（iOS App Store / Android Play / HarmonyOS AppGallery 均遵循各自应用商店分发规范；自动更新闭环专指桌面三端 Windows / macOS / Linux）。

## Further Notes

- 关联正式架构决策记录：**ADR-0028**、**ADR-0029**、**ADR-0030** 与 **ADR-0031**。
- 建议按四条高内聚、可并行推进的垂直切片批次（tracer-bullet）实施：
  - **批次 A（渲染架构代差升级 — ADR-0029）**：不可变 `Arc<RenderScene>` + 单槽邮箱独立渲染提交线程与后台同步屏障、持久化 `wgpu::PipelineCache`、帧间局部脏区差分算法、纯 Rust `tiny-skia` 生产级 **Software Renderer** 与 GPU 自动降级及跨后端像素黄金基线测试。
  - **批次 B（声明式跨语言 ABI 自动化 — ADR-0030）**：`IronsideBridge.h` header-only `__counted_by` 边界加固、确立层 A/层 B 边界、落地 Rust 单一真源绑定生成与 `xtask bindgen --check` 零漂移 CI 门禁、分模块清退手工 JNI/N-API 胶水并补全 Emoji/RAII 契约测试。
  - **批次 C（零拷贝硬件媒体与桌面自动更新 — ADR-0031）**：**GPU Renderer** `ExternalTextureHandle` 零拷贝外部纹理导入与 `NV12`/`P010` 片元着色器及 RGBA8 回退、`AppUpdater`（HTTPS + Ed25519 + SHA-256 + **Approval**/**EditLease** 协同 + 原子替换回滚）以及 `xtask` 签名清单生成与端到端模拟测试。
  - **批次 D（Android & HarmonyOS 真机闭环与全仓收口 — ADR-0028）**：Android & HarmonyOS 系统 CJK 字体内存映射发现、Android 多模块 Gradle 工程与 CI NDK/Gradle 门禁、HarmonyOS DevEco 工程模板与 `build-harmonyos` 脚本、真机/模拟器实测验收，以及同步更新 `FEATURE_MATRIX.md`、`GLOSSARY.md` 与 `CONTEXT.md`。
- 全部切片严守仓库工程红线：单文件 ≤ 500 行、16-crate（或新增合法第 4 层独立包时同步更新五层拓扑规则与 `xtask` 分层检查）五层单向依赖、第 4 层零横向依赖、默认构建零 `ironside-debug` 与零 Web DOM/WebView 残留，以及三端 + iOS + 无头 WASI 交叉门禁全绿。
