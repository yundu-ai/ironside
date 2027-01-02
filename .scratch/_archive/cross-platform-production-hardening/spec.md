# Spec: 跨平台生产级加固、性能跃迁与人体工学升级

Status: ready-for-agent

关联决策：ADR-0021、ADR-0022、ADR-0023（修订 ADR-002、ADR-004、ADR-005、ADR-0011、ADR-0014、ADR-0015、ADR-0016、ADR-0017、ADR-0019、ADR-0020）。术语遵循 `GLOSSARY.md`。

## Problem Statement

经过多轮迭代，Ironside 已具备领先同赛道的 **Agent Kernel**、**Semantic Tree**、MCP `2026-07-28` 契约与零残留 **Debug Mode** 基础，但对 48 个工业标杆开源项目（如 Skia、WebRender、ImGui、SDL3、Godot、Snapchat Valdi、Leptos、RmlUi、Textual、Ghostty、WezTerm）与 Ironside 全部源码的逐行审计暴露出四类阻止其跨入真实生产级的结构性短板：

1. **运行期交互与渲染存在多处静默断路**：桌面端 `:hover`/`:pressed` 切换、滚动条拖拽与声明式过渡动画不触发重绘；`Dialog`/`Popover`/`DropdownMenu`/`ComboBox`/`DatePicker` 点击外部关闭在真实宿主失效；`Key::Tab` 被运行时抢截导致代码编辑器缩进不可达；父 **Component** 重建直接重置子控件内部 **Signal**；移动端 Safe Area 与软键盘 `viewport_offset` 平移画面却未扣除 **Hit Test** 偏移，必然点偏；**Terminal Renderer** 直接忽略 `VectorGraphic` 导致图表空白、勾选态消失。
2. **GPU 与文本渲染存在明显性能黑洞与视觉失真**：**GPU Renderer** 每次提交批次都新建并销毁 GPU 缓冲；单个小面积 `backdrop_blur` 触发全屏拷贝与最多 6 轮全分辨率模糊 Pass；每个文本每帧重建排版缓冲且字形图集超过 4 页直接核爆清零；窗口默认选择非 sRGB **Surface** 导致非线性混合暗边且禁用 MSAA；文字与图片缺少圆角裁剪；**Terminal Renderer** 每次提交无条件堆克隆整张 **CellBuffer**。
3. **响应式内核缺关键原语且声明式编写成本过高**：`ironside-reactivity` 缺少无毛刺拓扑调度、**Scope**、**Memo**、**Effect**、`batch()` 与零拷贝借用（导致编辑器每次操作整份深拷贝 256 步撤销栈）；**Style** 有近五十个 `Option` 字段却无链式 Builder，内联容器不能直接绑事件，过程宏 `ui!` 在官方真实示例中调用率为 0；布局引擎遗漏边框占位、独立轴向溢出与 RTL 方向接线。
4. **平台解耦、协议传输、调试对等与治理口径失步**：`ironside-platform` 硬绑 `winit` 阻断 HarmonyOS 交叉链接；桌面全局快捷键有注册无回调、托盘/菜单未接入主事件循环、自定义原生视图三端均返回不支持；Streamable HTTP `POST /mcp` 每请求重建适配器导致订阅丢失与 Schema 重复编译；Windows Debug Named Pipe 仅广播名称未实现；Debug 模式每帧无条件跑全树诊断污染性能；`ironside-devtools` 分层标注违反第 4 层零横向依赖规则，且 README、架构规则与官网文档与代码事实严重分裂。

## Solution

以三阶段渐进交付（**P0 断路止血与治理对齐 → P1 GPU/响应式/人体工学性能跃迁 → P2 跨平台解耦与实证矩阵闭环**）把 Ironside 推向可验证的 Tier 2.5–3 生产水位：

1. **修复全部已暴露的运行期静默断路与视觉正确性缺陷**：在 **Runtime** 建立统一的 `RuntimeDirtyFlags` 作为重绘唯一真相源，补齐覆盖层外部点击关闭、控件优先消费 `Key::Tab`、`Tooltip` 延迟、焦点自动滚入视野与终端滚轮/矢量降级；在 **AppController** 与 **Hit Test** 确立 Safe Area 根布局约束与 `viewport_offset` 精确逆变换；在 **GPU Renderer** 启用线性 sRGB 混合、窗口可选 MSAA、全着色器圆角裁剪及嵌套圆角裁剪求交。
2. **改造 GPU、文本、布局与终端性能热路径**：为 **GPU Renderer** 引入持久按帧复用缓冲池与状态去重、ROI 降采样 Dual-Kawase 毛玻璃、紧凑包围盒离屏层池、文本排版 LRU 缓存与 Skyline/LRU 图集驱逐；为 **SceneBuilder** 加入滚动视口剔除与二分法文本截断/折行；为 **Terminal Renderer** 实现零冗余双缓冲复写与统一字素簇宽度计算。
3. **升级响应式图、运行时托管局部状态与声明式人体工学**：为 `ironside-reactivity` 补齐零拷贝 `with`/`update`、`set_if_changed`、**Scope**/**Memo**/**Effect**、`batch()` 与无毛刺两阶段拓扑调度；在 **Runtime** 引入按 `WidgetId` 托管的局部状态槽根除父级重建丢状态；补齐 **Style** 链式 Builder、一等布局原语、内联事件挂接与实用化 `ui!` 宏，并修补 `CodeEditor`、`DataTable`、`ToastHost`、`ColorPicker`、`ComboBox`、`DropdownMenu` 等核心控件硬伤。
4. **解耦跨平台宿主、持久化协议传输并建立实证能力矩阵**：将 `winit` 拆为 `ironside-platform` 可选桌面 feature 解除移动/鸿蒙阻塞；将桌面菜单/托盘与三端全局快捷键事件接入主循环；使 MCP Streamable HTTP 适配器持久化并支持 `GET /mcp` SSE 与非阻塞 Stdio 通知；实装 Windows Debug Named Pipe 与按需 `TreeDoctor` 诊断（新增受控截帧能力）；将 `ironside-devtools` 归正为第 5 层，统一全仓文档与官网口径，落地 `FEATURE_MATRIX.md` 实证治理。

## User Stories

### 运行期事件闭环与交互正确性

1. 作为桌面应用用户，当我把鼠标移到按钮上触发 `:hover` 或拖动容器滚动条时，我希望画面立即重绘反馈变化，而不是界面停滞直到下次无关状态变更。
2. 作为桌面应用用户，当我触发声明式过渡动画（如透明度或背景色渐变）时，我希望每一帧插值画面都真实渲染到屏幕上，而不是被重绘判定静默跳过。
3. 作为应用用户，当我打开 `Dialog`、`Popover`、`DropdownMenu`、`ComboBox` 或 `DatePicker` 后点击弹层外部区域时，我希望弹层立即收到关闭信号并收起，与桌面操作系统交互直觉一致。
4. 作为使用 `CodeEditor` 的开发者，当我按下 `Tab` 或 `Shift+Tab` 时，我希望编辑器优先消费按键完成代码缩进或反缩进，而不是焦点被运行时强制切走到下一个控件。
5. 作为使用键盘导航的用户，当我按 `Tab` 切换焦点时，我希望已禁用的控件自动被跳过，且滚动容器自动将新聚焦控件滚入可见视口。
6. 作为桌面应用用户，当我把鼠标悬停在带 `Tooltip` 的控件上时，我希望提示气泡遵循配置的延迟时长后出现，而不是鼠标刚划过就瞬间闪烁弹出。
7. 作为终端应用用户，当我滚动鼠标滚轮查看长列表时，我希望可滚动容器正常滚动且点击命中精确对应当前滚动后的可见项，同时 `Checkbox` 勾选态与图表在终端里具备清晰可读的字符降级而非空白。
8. 作为使用滚动后的多行输入框或代码编辑器的用户，当我在滚到底部的文本行点击定位光标时，我希望点击坐标计入容器自身滚动偏移并精准落到所点字符上。

### GPU 性能、视觉保真与终端性能

9. 作为高分屏桌面与移动应用开发者，我希望常规 UI 帧渲染复用持久化 GPU 缓冲池并去重管线状态切换，以便稳定维持高帧率并避免每帧驱动分配抖动。
10. 作为使用毛玻璃（`backdrop_blur`）界面的应用开发者，我希望模糊只处理元素局部 ROI 并采用降采样 Dual-Kawase 管线，以便同屏多个毛玻璃卡片仍保持流畅且显存可控，且在不支持表面直接拷贝的平台上仍能正确回退渲染。
11. 作为使用组透明度与圆角容器的界面设计师，我希望多层嵌套圆角裁剪能同时作用于背景、文字和图片，且容器级半透明自动隔离内部重叠子节点不产生双重混合伪影。
12. 作为关注视觉还原度的开发者，我希望 **GPU Renderer** 在线性 sRGB 光空间完成渐变、阴影与抗锯齿混合，并允许在窗口模式下按需启用 MSAA 消除斜线与圆角锯齿。
13. 作为渲染大量 CJK 与多字号文本的应用开发者，我希望文本排版结果按内容与样式缓存复用，且字形图集采用 LRU/Skyline 逐出策略，避免单帧触发整页清空与全量重光栅化卡顿。
14. 作为使用样式排版功能的开发者，我希望逗号分隔字体回退链、完整 9 档字重、`letter_spacing` 以及多行居中/右对齐在 GPU 上全部真实生效，且带填充的矢量路径能正确绘出。
15. 作为构建大型可滚动界面的开发者，我希望 **SceneBuilder** 在构图阶段跳过滚动视口外的不可见子树，并采用二分法进行文本截断与富文本折行，避免长页面出现 $O(N^2)$ 构图卡顿。
16. 作为运行高频刷新界面的终端应用开发者，我希望 **Terminal Renderer** 采用双缓冲原地复用而不在空差分帧整表堆克隆，并在国旗 Emoji、VS16 与 ZWJ 字素簇下保持布局测宽与终端光标严格同步。

### 响应式内核、组件状态保持与声明式人体工学

17. 作为使用 `ironside-reactivity` 的 Rust 开发者，我希望通过 `with` 与 `update` 零拷贝借用或原地修改 **Signal** 内部大对象，并通过 `set_if_changed` 在值未变时跳过通知，避免每帧深拷贝大型编辑器或表格状态。
18. 作为构建复杂派生状态的应用开发者，我希望使用 **Scope**、**Memo**、**Effect**、`batch()` 与 `untrack()` 组织响应式依赖图，并在菱形依赖变更时保证无毛刺（Glitch-Free）且仅计算一次，作用域销毁时自动回收全部订阅。
19. 作为编写复杂页面的应用开发者，当父 **Component** 因外部状态刷新重建时，我希望被协调复用的子控件（如输入框、下拉框、日期选择器、代码编辑器、数据表）自动保留其由 **Runtime** 托管的焦点、弹层开关、高亮与滚动等局部状态，不再被意外重置。
20. 作为应用开发者，我希望通过简洁的链式 **Style** Builder、一等布局原语（`row`/`col`/`spacer`）和内联容器事件挂接快速拼装界面，不必为每个水平行或可点击区块手写十行 `Option` 结构体或拆出独立 `Component` 结构体。
21. 作为倾向声明式模板语法的开发者，我希望 `ui!` 过程宏直接复用链式样式、一等控件构造并正确将事件绑定到目标子节点而非外层组件，并能在官方真实示例中直接参考最佳实践。
22. 作为使用标准控件库的开发者，我希望 `ToastHost` 作为非阻断覆盖层悬浮在角落并支持自动消失 TTL，`DataTable` 支持带 **Pointer Capture** 的流畅列宽拖拽、自定义比较排序与键盘滚动跟随，`ComboBox` 弹层自动限高滚动，`DropdownMenu` 方向键自动跳过禁用项，`Button` 尊重调用方传入的文本色覆盖。
23. 作为使用复杂布局与国际化的开发者，我希望 Taffy 正确把边框宽度计入盒模型占位，支持独立 `overflow-x`/`overflow-y`、`margin: auto`、Grid `minmax`/`auto-fit` 轨道、`Direction::Rtl` 镜像布局以及 2D 变换下的精准 **Hit Test**。

### 跨平台解耦、移动端坐标与桌面系统集成

24. 作为面向移动端（iOS/Android）与 HarmonyOS 集成 Ironside 的工程师，我希望关闭 `ironside-platform` 的桌面 `winit-host` feature 后能够干净编译出不携带 `winit` 的原生库产物，并通过通用应用装配入口而非写死的演示 Todo 工厂启动业务界面。
25. 作为移动端用户，当应用运行在刘海屏设备或弹起软键盘时，我希望安全区作为根布局内边距生效、视口避让平移与触摸 **Hit Test** 坐标严格 1:1 对齐，绝不出现“看在这点在那”的偏移。
26. 作为桌面应用开发者，我希望通过 `WinitHost` 直接接收原生菜单点击、系统托盘交互与三端已注册全局快捷键的事件回调，不再需要在示例层绕开平台抽象手工拼装事件桥接。
27. 作为桌面应用开发者，我希望系统文件对话框支持非阻塞调用路径以避免冻结界面渲染，且桌面宿主能够向应用报告系统无障碍视觉偏好（如浅/深色、减弱动态效果或高对比度）。

### 协议持久化、Debug 附着与实证治理

28. 作为通过 Streamable HTTP 接入 Ironside MCP `2026-07-28` 服务的远程或并发客户端，我希望在 `POST /mcp` 注册的资源订阅能够持久存活、通过 `GET /mcp` SSE 流持续收到更新推送并可通过 `DELETE /mcp` 释放会话，同时无需每次请求重复编译 JSON Schema。
29. 作为通过 Stdio 连接 MCP 服务的 AI Agent，我希望即使客户端处于静默等待状态，**Agent Kernel** 产生的资源变更通知也能及时主动刷出，而不被阻塞在下一次请求读取上。
30. 作为 Windows 平台的开发者，我希望在开启 **Debug Mode** 后，`ironside-inspector` 与 `is` CLI 能够真实通过本地 Named Pipe 附着到运行中的应用，获得与 macOS/Linux Unix Socket 同等的观测与诊断体验。
31. 作为开启 `debug` feature 进行性能调优的开发者，我希望在未打开 F12 叠层且无外部 **Inspector** 附着时，渲染循环不会每帧同步运行全树 `TreeDoctor` 克隆诊断，以免调试代码本身扭曲帧耗时。
32. 作为通过 MCP 辅助排查界面视觉缺陷的 AI Agent，我希望调用受控只读截图工具获取当前窗口或无头画布的帧图像，以便结合 **Semantic Tree** 与 `TreeDoctor` 完成视觉验证。
33. 作为评估或采用 Ironside 的外部架构师与维护者，我希望根目录 `FEATURE_MATRIX.md` 以自动化门禁为依据诚实标明每个平台与能力的 `Verified`/`Partial`/`Scaffold`/`Unsupported` 状态，且根清单、架构规则、双语 README 与官网文档对 Crate 分层、版本号与协议版本的口径完全一致。

## Implementation Decisions

### 1. GPU、文本与终端渲染架构决策（落实 ADR-0021）

- **GPU 缓冲池化与状态去重**：在 `ironside-render-gpu` 中以按帧游标复用的动态增长缓冲池替代每批次即时创建 GPU 缓冲；在批次提交循环中维护当前管线、绑定组、顶点缓冲与裁剪区状态缓存，避免冗余驱动调用；复用每帧编码临时集合与 `RenderScene` 构建缓冲容量。
- **模糊与离屏层紧凑化**：将 `backdrop_blur` 改造为局部 ROI 拷贝加 1/4（大半径 1/8）降采样 Dual-Kawase 模糊；当窗口 **Surface** 不支持源拷贝时自动切入中间渲染目标保证视觉一致；离屏 `LayerSlot` 按包围盒尺寸分桶池化并在连续闲置后回收；对含多子节点且透明度小于 1 的容器按组透明度隔离合成。
- **色彩、MSAA、裁剪与路径填充**：窗口与离屏管线统一采用 sRGB 格式并在着色器输入端执行线性解码；开放窗口级 MSAA 采样数配置；在字形与图片着色器中统一接入圆角裁剪蒙版，裁剪栈维护多层圆角边界交集并读取四角独立圆角；为 `DrawCall::Path` 增加可选填充样式并解除矢量缓存键与窗口尺寸的强绑定。
- **文本缓存与图集管理**：新增按内容、样式指纹、折行宽度与字体代际索引的 LRU 排版缓存；以 Skyline/LRU 策略改造 `GlyphAtlas` 驱逐逻辑并在字体注册同步时复位页打包游标；支持逗号分隔字体回退链、完整 9 档字重、`letter_spacing` 与按行宽计算的对齐偏移；将 **SceneBuilder** 滚动视口剔除与二分法文本截断/折行接入构图热路径。
- **终端优化与一致性**：`ironside-render-terminal` 采用双 **CellBuffer** 原地交换/复写消除无条件整表克隆，使用精细 SGR 关闭码，统一字素簇分段与测宽规则（含 Regional Indicator、VS16 与 ZWJ），并为 `VectorGraphic` 提供确定性字符降级绘制。

### 2. 响应式内核、组件状态与声明式人体工学决策（落实 ADR-0022）

- **响应式图升级**：在 `ironside-reactivity` 保持零外部依赖与 `!Send` 模型的前提下，新增 `with`、`update`、`set_if_changed`、`untrack`、`batch` 以及 **Scope**、**Memo**、**Effect**；内部改用版本号与脏标记驱动的两阶段拓扑调度（push-dirty / pull-validate），保证菱形依赖无毛刺与单次求值。
- **运行时托管局部状态**：在 `ironside-engine` 的 **Runtime** 中为已挂载 `WidgetId` 引入类型化局部状态槽并在 `BuildContext` 暴露受控访问入口；协调器复用旧 `WidgetId` 时延续其状态槽，卸载时连同关联 **Scope** 自动释放；迁移 `ironside-widget` 全部带内部状态的控件至托管状态槽，清除 `build()` 内直接写外部 **Signal** 的反模式。
- **统一脏位与事件闭环**：在 **Runtime** 中维护单一 `RuntimeDirtyFlags` 汇总结构变更、交互样式态、滚动/滚动条拖拽、活跃过渡动画与覆盖层变更，桌面/终端/移动宿主全部据此判定重绘；调整键盘分发使聚焦 **Widget** 先处理 `Key::Tab`、禁用节点不可聚焦、焦点移动按需触发 `scroll_into_view`；桌面与终端宿主接入覆盖层外部点击关闭与 `TooltipDelay`；指针局部坐标扣除目标节点自身滚动偏移；终端宿主接入滚轮处理与带滚动/覆盖层感知的 **Hit Test**。
- **人体工学与布局补齐**：在 `ironside-core` 为 **Style** 添加全覆盖链式 Builder；在 `ironside-widget` 增加 `row`/`col`/`spacer` 一等布局组合原语与内联事件挂接，重构 `ui!` 过程宏使其与流式 Builder 完全等价并修复子节点事件绑定作用域，在官方核心示例中落地使用；修正 `ToastHost`（迁移为覆盖层并支持 TTL）、`DataTable`（接入 **Pointer Capture** 列宽拖拽、类型化排序与键盘滚动同步）、`ComboBox`（弹层限高滚动）、`DropdownMenu`（跳过禁用项与悬停高亮）及 `Button`（尊重外部文本色覆盖）；在 **Layout Engine** 补齐 Taffy 边框占位、独立轴向溢出、`margin: auto`、Grid 扩展轨道、RTL 方向映射与 2D 变换逆矩阵 **Hit Test**。

### 3. 跨平台解耦、协议传输与实证治理决策（落实 ADR-0023）

- **平台特性解耦与移动端坐标不变量**：将 `winit` 从 `ironside-platform` 拆入默认开启的 `winit-host` feature，使无桌面窗口目标可干净编译且不再阻断 HarmonyOS 交叉链接；为移动 C-FFI 补充通用业务应用注册入口；**AppController** 将四向 Safe Area 作为根布局内边距生效，并在存在 `viewport_offset` 时于 **Hit Test** 前施加精确逆变换。
- **桌面服务事件闭环**：在桌面宿主事件循环中真实接入原生菜单、托盘图标与三端全局快捷键事件回调，为桌面文件对话框提供非阻塞调用模式并补充基础系统无障碍视觉偏好探测。
- **MCP `2026-07-28` 持久化与 Windows Debug IPC**：在 `ironside-protocol` 的 HTTP 网关中以带生命周期上限的共享/会话化适配器替代每请求临时重建，补齐 `GET /mcp` SSE 推送与 `DELETE /mcp` 会话回收；改造 Stdio 传输使待发资源通知不再被同步读行阻塞；在 `ironside-devtools` 与 `ironside-protocol` 实现真实的 Windows Named Pipe 本地附着通道与可复用连接会话；在 `ironside-devtools` 仅当 F12 叠层可见或存在活跃附着 **Inspector** 时执行每帧 `TreeDoctor` 与快照发布，并新增受控只读帧截图 MCP 工具。
- **拓扑分层纠偏与单源治理**：在根配置、架构规则、中英文 README、官网文档及 `xtask` 发布清单中将 `ironside-devtools` 正式归入第 5 层，严格恢复第 4 层零横向依赖；统一全仓版本号、Crate 清单与 MCP `2026-07-28` 描述并清除官网中不存在的 Slang / Ray Tracing 宣传；在仓库根目录落地 `FEATURE_MATRIX.md`，并将 `--features debug`、无 `winit-host` 最小特性构建与扩展后的 macOS/Windows 测试纳入 CI 门禁。

## Testing Decisions

### 什么是好测试

- **只断言外部可观察契约与行为，不绑定内部私有字段或实现细节**：关注视觉像素输出（圆角裁剪、线性混合、毛玻璃、字体样式）、交互事件结果（重绘标志、弹层关闭、Tab 缩进、滚动命中坐标）、响应式输出一致性（零毛刺求值次数、状态跨重建保留）、协议线缆帧（HTTP SSE / Named Pipe / Stdio 推送）与构建依赖图契约。
- **优先无头确定性与真实传输，拒绝伪造桩**：图形验证使用无头 GPU 渲染像素回读，协议与调试附着使用测试内拉起的真实本地 HTTP/Socket/Named Pipe 端点，跨端解耦使用真实 Cargo 特性组合与依赖树断言。

### 五条高层测试接缝（优先复用既有接缝，最少化接缝数量）

1. **无头宿主与交互运行时接缝（复用 `DesktopApp` / `TerminalApp` / `AppController` 集成测试接缝）**：
   - 在无真实窗口条件下通过宿主入口注入物理指针、滚轮、键盘、时钟推进、安全区与软键盘偏移，验证 `needs_redraw` 触发（hover/滚动条/过渡动画）、覆盖层外部点击关闭、控件优先消费 `Key::Tab`、父级重建后局部状态保留、移动端 `viewport_offset` 与 **Hit Test** 坐标 1:1 对齐，以及 `ToastHost`/`DataTable`/`CodeEditor`/`ComboBox`/`DropdownMenu` 真实交互闭环。
   - 既有先例：`crates/ui` 现有的桌面 GPU 端到端测试、宿主输入映射测试、移动端输入与控制器测试，以及 `crates/engine` 的覆盖层、过渡与滚动容器集成测试。
2. **无头 GPU 与终端渲染输出接缝（复用 `GpuRenderer::render_to_rgba` 与 `TerminalRenderer` / `CellBuffer` 接缝）**：
   - 通过无头 RGBA 回读验证文字与图片圆角裁剪无溢出、多层圆角裁剪求交、ROI 降采样 `backdrop_blur` 视觉收敛、sRGB 线性混合、多页字形图集高压力下不发生全清乱码、路径填充与字体回退链；通过 `CellBuffer` 与 ANSI 差分输出验证 `VectorGraphic` 字符降级、国旗/VS16/ZWJ 宽度对齐与空差分零冗余输出。
   - 既有先例：`crates/render-gpu` 现有的无头图元/文本/矢量集成测试，以及 `crates/render-terminal` 的终端渲染与宿主测试。
3. **响应式内核公开 API 接缝（复用 `ironside-reactivity` 公开接口与属性测试接缝）**：
   - 仅经公开原语（`Signal`/`Scope`/`Memo`/`Effect`/`batch`/`with`/`update`）验证菱形依赖无毛刺与单次求值、等值短路、零拷贝借用（计数克隆次数为 0）及作用域销毁自动退订。
   - 既有先例：`crates/reactivity` 既有的属性测试套件。
4. **协议与调试传输端到端接缝（复用 `ironside-protocol` HTTP/MCP 与 `ironside-devtools` 本地附着接缝）**：
   - 拉起真实 Axum `/mcp` 端点验证 `POST /mcp` 订阅持久化、`GET /mcp` SSE 推送、`DELETE /mcp` 会话清理与 Schema 缓存复用；使用管道验证 Stdio 非阻塞通知刷出；通过本地端点（Unix Socket 与 Windows Named Pipe）验证调试附着、按需 `TreeDoctor` 与受控帧截图工具。
   - 既有先例：`crates/protocol` 现有的 HTTP/SSE 端到端测试与 MCP 协议适配器测试，以及 `crates/devtools` 与 `crates/ui` 的 `debug_mode_e2e` 集成测试。
5. **工作区构建拓扑、特性隔离与文档一致性门禁接缝（复用 CI / `xtask` / 前端单测接缝）**：
   - 通过 `cargo tree` / 交叉 `clippy` / 全工作区测试验证关闭 `winit-host` 零 `winit` 依赖、第 4 层零横向依赖、默认构建零 Debug 残留、`--features debug` 全量通过，以及官网双语单元测试与元数据一致性校验。
   - 既有先例：`crates/xtask` 的 release 残留检查、仓库 CI 工作流与 `apps/web` 的 Vitest 契约测试。

## Out of Scope

- 不在本规格内将 `ironside-render-gpu` 矢量引擎重写为 `vello` / PLS 计算着色器，也不引入 WebRender 级 Retained Tile/Picture Caching（已于 ADR-0021 明确延后触发条件）。
- 不在本规格内引入浏览器真实 DOM 监听或 HTML/CSS 解析运行时（继续恪守 Ironside 以桌面、移动、鸿蒙、终端与无头/WASM 为目标的纯 Rust 路线）。
- 不在本规格内引入 FFmpeg/GStreamer/cpal 等重型原生音视频编解码库，也不在无本机移动 SDK 环境下强行伪造 iOS/Android/HarmonyOS 真机签名安装包（三端打包产物在具备对应 Runner 前如实在 `FEATURE_MATRIX.md` 标为 `Scaffold`）。
- 不在本规格内实现移动端设备系统服务全集（相机、生物识别、推送通知、Keychain、传感器）或 Rust 运行期亚秒热修补（Subsecond）。
- 不在本规格内将 `ironside-ui` 或 `ironside-plugins` 改为 `publish = true`，也不扩展插件 WIT 以允许插件直接注入任意自定义 GPU 渲染树。
- 不在本规格内引入远程 OAuth 2.1 / 多租户云端 MCP 鉴权网关或 `sampling`/`tasks` 异步长任务协议扩展。

## Further Notes

- 对应正式架构决策记录为 **ADR-0021**、**ADR-0022** 与 **ADR-0023**，实施前无需再补充前置决策讨论。
- 建议后续通过工单拆解（tracer-bullet 垂直切片）按三批顺序推进：
  - **批次 A（止血与对齐）**：`RuntimeDirtyFlags` 与桌面重绘修复、覆盖层外部点击与 `Key::Tab` 优先消费、移动端 `viewport_offset` 逆变换与 Safe Area 根布局、圆角裁剪/sRGB 修复、终端 `VectorGraphic` 降级与零克隆双缓冲、MCP HTTP 会话化与文档/第 5 层拓扑纠偏。
  - **批次 B（性能与人体工学）**：GPU 缓冲池 + ROI 降采样模糊 + 排版缓存 + LRU 图集、`ironside-reactivity` 无毛刺图与 `with`/`update`、**Runtime** 托管组件局部状态槽、**Style** Builder + 布局原语 + 实用化 `ui!` + 核心控件打磨、Taffy 布局缺口补齐。
  - **批次 C（跨端解耦与实证闭环）**：`ironside-platform` 拆分 `winit-host` feature、桌面菜单/托盘/快捷键事件闭环、Windows Named Pipe 与按需诊断/截帧、补全 CI 矩阵与落地 `FEATURE_MATRIX.md`。
- 每一批切片均须独立通过单文件 ≤ 500 行检查、跨平台（macOS/Linux/Windows）与 WASM `clippy`/测试门禁以及默认构建零 Debug 残留校验。
