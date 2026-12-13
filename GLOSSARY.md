# Ironside UI Framework

Rust-first 跨平台混合渲染 UI 框架，面向桌面、移动和终端，不依赖 HTML、CSS、DOM 或 WebView。

## Language

### 组件层

**Component**：
开发者编写的可组合声明单元，定义属性、状态订阅和子组件组合关系。
_Avoid_: 视图（View，会与 View trait 冲突）、元素（Element）

**Widget**：
**Component** 被 **Runtime** 实例化后，在 **Widget Tree** 中存在的语义节点。一个 **Component** 定义产生一个 **Widget** 实例。
_Avoid_: 组件实例（Component Instance）

**Widget Tree**：
**Runtime** 管理的全部 **Widget** 实例的层级结构。对应开发者视角的组件树，但持有运行时状态。
_Avoid_: 组件树（Component Tree）

### 布局层

**Layout Tree**：
布局计算所使用的节点与约束信息，从 **Widget Tree** 推导而来。**Layout Engine** 消费它并产出 **Computed Geometry**。
_Avoid_: Render Tree（已被 **RenderScene** 和浏览器 Render Tree 两者占用）

**Constraints**：
父节点向子节点传递的尺寸约束范围（min/max width/height）。
_Avoid_: 限制、边界

**Computed Geometry**：
**Layout Engine** 对某节点的输出：在统一坐标系中确定的 position + size。
_Avoid_: 布局结果、LayoutResult

**Style**：
附着在 **Widget** 上的类型化布局与视觉属性集合（尺寸、间距、排版方向、颜色、字号等），供 **Layout Engine** 与各 **Renderer** 消费。
_Avoid_: CSS、Props（Props 属于 **Component** 字段）

**TextMeasurer**：
由具体 **Renderer** 或平台层向 **Layout Engine** 提供的文本尺寸测量协议，用于在不耦合字体引擎或终端字符宽度的前提下计算文本 **Widget** 的宽高。
_Avoid_: Font Engine、Text Renderer

**Hit Test**：
根据输入坐标在 **Computed Geometry** 上反查命中最顶层 **Widget** 的过程，用于把原始指针位置映射为 **Event** 的目标节点。
_Avoid_: Picking、Raycast

### 渲染层

**RenderScene**：
与任何具体 **Renderer** 解耦的视觉场景描述：几何、裁剪、变换、颜色、图像、文本绘制指令。不包含 GPU 对象或平台 View 句柄。
_Avoid_: Render Tree、Draw List

**SceneBuilder**：
将 **Widget Tree** 与 **Computed Geometry** 翻译为统一 **RenderScene** 的转换组件，供 **GPU Renderer** 与 **Terminal Renderer** 共享消费。
_Avoid_: Paint Pipeline、Draw Builder

**Renderer**：
消费 **RenderScene**（或原生视图节点）并输出像素、终端 Cell 或平台控件的后端实现。三种官方类型：**GPU Renderer**、**Native Renderer**、**Terminal Renderer**。
_Avoid_: 后端（歧义）

**GPU Renderer**：
使用 GPU（wgpu 路径）将 **RenderScene** 转换为帧缓冲像素的 **Renderer**。
_Avoid_: 自绘渲染器

**Native Renderer**：
通过 **Platform Host** 创建和管理真实操作系统原生控件的 **Renderer**，不绘制像素。
_Avoid_: 系统控件渲染器、平台渲染器

**Terminal Renderer**：
将 **Widget** 语义和 **Computed Geometry** 映射为终端 Cell/Buffer 的 **Renderer**。独立后端，不依赖 **GPU Renderer**。
_Avoid_: TUI 渲染器

**CellBuffer**：
**Terminal Renderer** 输出的二维字符单元格内存画布，记录每个行列位置的字符、前景色与背景色，独立于真实终端设备。
_Avoid_: Screen Buffer、TTY Buffer

**Native View Island**：
同一窗口内，原生平台控件与 **GPU Renderer** 自绘内容共存的边界区域。**Native View Island** 有明确的生命周期、坐标同步、Z-order 和能力限制契约。
_Avoid_: 原生视图、Native View（指单个视图对象，Island 特指混合区域）

### 平台层

**Platform Host**：
提供窗口、Surface、系统事件循环、输入设备、IME、剪贴板、原生 View 宿主等宿主系统能力的抽象层。不决定 UI 如何布局或绘制。
_Avoid_: 平台、Host（无前缀时歧义）

**Surface**：
由 **Platform Host** 提供、**GPU Renderer** 写入像素的绘制目标（如 Metal Drawable、D3D Swap Chain 等）。
_Avoid_: 窗口画布

**AppController**：
面向移动端与鸿蒙等外部原生应用壳暴露的统一生命周期与事件转发控制器，将宿主回调收口为对内部 **Runtime** 与 **Renderer** 的受控调用。
_Avoid_: App Bridge、Engine Handle

### 响应式层

**Signal**：
持有单个可观察值的响应式基础单元。读写可分为 **ReadSignal** 和 **WriteSignal**。`!Send`，仅限 UI 线程。
_Avoid_: 状态（State，歧义太广）、Observable

**Scope**：
管理一组 **Signal**、**Memo**、**Effect** 生命周期的所有者。**Scope** 释放时自动清理其下所有订阅和副作用。
_Avoid_: Context、Owner

**Effect**：
当其依赖的 **Signal** 或 **Memo** 变化时自动重新执行的副作用函数。在 **Scope** 内存活。
_Avoid_: Subscriber、Watcher

**Memo**：
派生自其他 **Signal** 的缓存计算值；仅在依赖变化时重新计算。
_Avoid_: Computed、Selector

### 插件层

**Plugin**：
拥有独立 **Plugin Manifest**、生命周期、版本约束和权限声明的运行期可加载扩展包。区别于 Cargo feature（编译期能力选择）。
_Avoid_: 扩展、addon

**Plugin Manifest**：
描述 **Plugin** 身份、版本、API 兼容范围、入口、目标平台、依赖和权限请求的元数据文件。
_Avoid_: 插件配置、plugin.toml（格式名不是概念名）

**Extension Point**：
宿主应用显式开放、供 **Plugin** 注册贡献的受控挂接位置（如 `app.sidebar`、`app.command`）。**Plugin** 只能向已声明的 **Extension Point** 贡献，无法修改 **Widget Tree** 内部状态。
_Avoid_: 钩子（hook，不严格区分权限边界）、插槽（slot，前端语义污染）
