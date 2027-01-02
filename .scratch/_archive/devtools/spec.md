# Debug Mode 与 Inspector

**Status:** done

关联决策：ADR-0019。术语见 `GLOSSARY.md`「调试与可观测层」。

---

## 问题陈述

开发者调试 Ironside 应用时，除 **Agent Kernel** 外的各层几乎是黑盒。开发者无法回答这些问题：

- 某次 **Signal** 写入触发了哪些 **Effect**、**Memo**？
- 哪些 **Widget** 因为什么原因被差分重建？
- 一次布局计算了多少脏节点、耗时多久？
- 一次点击的 **Hit Test** 命中链和事件冒泡路径是什么？
- 一帧在 reactivity → 重建 → 布局 → **SceneBuilder** → **Renderer** 各阶段分别花了多长时间？

现有可观测能力有两项，都不适合本地排障：

- `KernelTraceObserver` 只覆盖内核。
- `ironside-protocol` 的 `otel` 面向生产链路追踪，并且强制脱敏，而本地排障恰恰需要被脱敏掉的细节。

此外，Ironside 没有类似浏览器开发者工具的可视化调试手段。开发者只能靠 `println!` 和猜测排障，这些临时代码还容易被带进正式发布构建。

## 解决方案

提供两项能力。

**Debug Mode**：在开发构建中，用环境变量 `IRONSIDE_DEBUG`（`1` 表示全部，也可以按层过滤，例如 `layout,render`）或宿主 API 开启。开启后，从 reactivity 到 platform 的每一层都会在关键环节上报结构化的 **Debug Event**。终端里会输出按层着色、按帧分组、按父子环节缩进的可读日志，也可以录制成 `.ironside-trace` 文件，或者导出到 Perfetto 查看性能瀑布图。正式发布的构建产物中，不残留任何调试代码。

**Inspector**：通过 `cargo install ironside-devtools` 安装，命令为 `ironside-inspector`。它能列出本机所有处于 **Debug Mode** 的应用，并以只读 **Actor** 身份附着上去。它提供以下面板：

- **Elements**：浏览 **Widget Tree** 和 **Semantic Tree**，选中节点后在原应用里高亮它的布局盒。
- **Console**：过滤 **Debug Event** 流。
- **Performance**：查看帧瀑布图。
- **Actions**：查看 **Action Log**，以及 **EditLease** 和 **Approval** 的状态，并按 **Revision** 做时间旅行。
- **Signals**：查看响应式依赖图。

应用内还提供 F12 调试叠层，显示 FPS、布局盒边框和重绘闪烁。

## User Stories

### 开启与零残留

1. 作为应用开发者，我希望在 dev 构建中只开一个 `debug` feature，再设置 `IRONSIDE_DEBUG=1`，就能看到所有层的调试日志，不需要逐个 crate 配置。
2. 作为应用开发者，我希望能用 `IRONSIDE_DEBUG=layout,render` 只看我关心的层，以免日志刷屏。
3. 作为应用开发者，我希望不设置 `IRONSIDE_DEBUG` 时，即使开了 `debug` feature，也几乎没有运行时开销。
4. 作为发布负责人，我希望 release 构建中不含任何埋点代码、调试字符串，也不链接 `ironside-debug`，这样发布产物就是干净的。
5. 作为发布负责人，我希望即使在 release profile 下误开了 `debug` feature，调试代码也照样被剔除。
6. 作为框架维护者，我希望 CI 自动扫描 release 产物，确认没有调试残留，以便及时发现零残留承诺被破坏。
7. 作为只使用 `ironside-reactivity` 的独立用户，我希望默认情况下它仍然零依赖。

### 各层 Debug Event

8. 作为应用开发者，我希望看到每次 **Signal** 写入、**Effect** 重跑、**Memo** 重算，以及订阅数的变化，以便定位多余的响应式更新。
9. 作为应用开发者，我希望看到每次差分重建涉及哪些 **Component**，以及重建的原因，以便消除无意义的重建。
10. 作为应用开发者，我希望看到组件挂载、卸载、焦点变化，以及 **Pointer Capture** 的获取和释放。
11. 作为应用开发者，我希望看到一次输入事件的 **Hit Test** 命中链和冒泡路径，以便排查点击无响应的问题。
12. 作为应用开发者，我希望看到每次布局的脏节点数、Taffy 计算耗时，以及节点的 **Computed Geometry**。
13. 作为应用开发者，我希望看到 **SceneBuilder** 每帧的图元数量，以及 **Renderer** 各阶段耗时、draw call 数和重绘原因。
14. 作为终端应用开发者，我希望看到 **Terminal Renderer** 每帧差量刷新的 **CellBuffer** 单元格数量。
15. 作为桌面应用开发者，我希望看到 **Platform Host** 的窗口事件、**Surface** 尺寸变化，以及 **Native View Island** 的生命周期。
16. 作为插件开发者，我希望看到 **Plugin** 的加载、**Capability** 授予与拒绝，以及向 **Extension Point** 贡献的内容。
17. 作为应用开发者，我希望 **Agent Kernel** 的 6 步管线在 **Debug Mode** 下也以 **Debug Event** 呈现，并且和 UI 层事件处在同一条时间线上。
18. 作为应用开发者，我希望每条 **Debug Event** 都带有层、环节、帧序号和 **Revision**，以便把 UI 现象和状态变更对应起来。

### 终端输出、录制与导出

19. 作为应用开发者，我希望终端日志按层着色、按帧分组，并按父子环节缩进，像浏览器 Performance 面板的文字版一样好读。
20. 作为应用开发者，我希望在丢弃事件时看到丢弃计数提示，而不是让事件悄无声息地丢失。
21. 作为应用开发者，我希望把一次调试会话录制成 `.ironside-trace` 文件，发给同事复现问题。
22. 作为性能工程师，我希望把录制导出为 Chrome Trace Event JSON，然后用 Perfetto 或 `chrome://tracing` 查看帧瀑布图。
23. 作为已经使用 OpenTelemetry 或 `tracing` 的团队，我希望通过可选的 **Debug Sink** 桥接，把 **Debug Event** 接入现有工具链。

### F12 调试叠层

24. 作为应用开发者，我希望按 F12 就能在应用内看到 FPS 和帧耗时。
25. 作为应用开发者，我希望叠层能显示布局盒边框（margin、padding、content），以便排查布局错位。
26. 作为应用开发者，我希望叠层能闪烁标出本帧重绘的区域，以便发现过度重绘。

### Inspector 附着与安全

27. 作为应用开发者，我希望启动 `ironside-inspector` 后，能看到本机所有处于 **Debug Mode** 的应用（pid、应用名），并选择附着到其中一个。
28. 作为 Windows 开发者，我希望 **Inspector** 和 macOS、Linux 上一样可以附着，用 named pipe 实现。
29. 作为应用开发者，我希望 **Inspector** 不能修改应用状态，附着调试不会意外触发 **Action**。
30. 作为安全负责人，我希望 release 构建的应用根本不开调试端点，也不写发现文件。
31. 作为 AI Agent 集成者，我希望 Agent 通过 MCP 拿到的调试资源，和 **Inspector** 拿到的完全一致，以便 Agent 能自行排障。

### Inspector 面板

32. 作为应用开发者，我希望在 Elements 面板浏览 **Widget Tree** 和 **Semantic Tree**，并查看选中节点的 **Style** 和 **Computed Geometry**。
33. 作为应用开发者，我希望在 Elements 面板选中节点后，原应用里的对应布局盒会被高亮。
34. 作为应用开发者，我希望 Console 面板能实时显示 **Debug Event** 流，并能按层、环节、帧、**Component** 过滤和搜索。
35. 作为应用开发者，我希望 Performance 面板能按帧显示各阶段耗时的瀑布图，并标出超出帧预算的帧。
36. 作为应用开发者，我希望 Actions 面板能显示 **Action Log**，以及 **EditLease** 和 **Approval** 的当前状态。
37. 作为应用开发者，我希望在 Actions 面板拖动到任意 **Revision**，查看当时的 **Semantic Tree** 和相关 **Debug Event**，并且运行中的应用不受影响。
38. 作为应用开发者，我希望 Signals 面板能显示响应式依赖图，并标出是哪个 **Signal** 触发了最近一次重建。
39. 作为应用开发者，我希望 **Inspector** 能打开 `.ironside-trace` 文件，离线查看所有面板。
40. 作为应用开发者，我希望在终端里就能用 TUI 版 **Inspector**，而在桌面环境下可以使用 GPU 窗口版。

### 平台覆盖

41. 作为 wasm 开发者，我希望埋点在 wasm 上也能编译运行，并输出到浏览器 console 或标准输出这类本地 **Debug Sink**。
42. 作为框架维护者，我希望 `ironside-debug` 纳入现有的 wasm 门禁。

## 实现决策

### 模块与拓扑

- **新增 `ironside-debug`（第 1 层）**：零外部依赖，也零内部依赖，可以发布。它提供以下内容：
  - **Debug Event** 数据模型：层、环节、帧序号、可选 **Revision**、时间戳、可选耗时、父环节标识、有限键值字段。
  - 层枚举，以及 **Debug Sink** trait。
  - 线程本地的有界环形缓冲：默认 64K 条，写满后丢弃最旧的事件并累计丢弃计数。
  - 埋点宏，以及运行时按层过滤的配置，配置从 `IRONSIDE_DEBUG` 解析。
- **各层的可选依赖**：其余 crate 都新增默认关闭的 `debug` feature，只有它会引入对 `ironside-debug` 的依赖，并级联开启下层的 `debug`。`ironside-reactivity` 默认零依赖，开启 `debug` 后只依赖 `ironside-debug`。
- **新增 `ironside-devtools`（第 5 层）**：可以发布，同时提供库和名为 `ironside-inspector` 的二进制。
  - 它**只依赖已发布的 crate**，不依赖 `ironside-ui`，因为后者设置了 `publish = false`。
  - 库部分包括：终端美化 **Debug Sink**、`.ironside-trace` 的录制和读取、Chrome Trace Event JSON 导出、**Inspector** 客户端，以及各面板的 UI。
- **拓扑数量**：Workspace 从 13 个 crate 变为 15 个，crates.io 发布集合从 10 个变为 12 个。以下位置的包数量口径要同步修改：
  - ADR-0014、ADR-002 的措辞
  - `.agents/rules/ironside-architecture.md` 的层级清单与门禁命令
  - README
  - 官网中英文 catalog，要对称修改，并由测试守卫
  - xtask 的发布拓扑顺序

### 用户侧调试入口（`ironside-devtools` 承接）

- `ironside-ui` 保持 `publish = false`。crates.io 用户的唯一调试入口是 `ironside-devtools` 的库 API，`ironside-devtools` 只依赖已发布的 crate。
- 用户在 dev 依赖中加入 `ironside-devtools`，开启它的 `debug` feature，即可级联开启所有已发布下层 crate 的 `debug` feature。这就是用户故事 1 里"只开一个 feature"的落点。
- 库 API 提供一个 Debug Mode 装配入口，由用户在自己的宿主循环里调用：
  - 读取 `IRONSIDE_DEBUG`，注册默认的终端 **Debug Sink**。
  - 每帧排空缓冲，再分发给各个 Sink。
  - 在桌面端开启附着端点，并写入发现文件。
  - 提供 F12 叠层的绘制数据。
- 该入口只依赖 `ironside-engine`、`ironside-kernel`、`ironside-protocol` 这些已发布 crate 的公开接口，不感知用户使用的是哪个宿主。
- `ironside-ui` 的 `DesktopHost` 只是这个入口的一个调用方，仓库内示例因此和外部用户走同一条路径。
- F12 叠层的绘制由宿主通过 ADR-0017 的 overlay stack 完成。叠层数据和绘制辅助由 `ironside-devtools` 提供，宿主只负责把它挂到 overlay stack 上。

### 零残留剔除

- 埋点只能用 `ironside-debug` 提供的宏书写。宏只在 `feature = "debug"` 和 `debug_assertions` 同时成立时展开；否则展开为空，也不对参数求值。
- 禁止在埋点宏之外手写 `cfg(feature = "debug")` 的调试逻辑。宿主侧的 Sink 装配、端点开启、F12 叠层同样受这两个条件共同约束。
- xtask 新增 release 残留扫描门禁：构建一个开启全部 `debug` feature 的 release 示例，扫描产物中的符号和字符串，确认不含调试模型类型名，也不含埋点使用的环节标识字符串。

### 事件与投递

- **Debug Event** 可以携带未脱敏的本地细节。它与 OTel 是两套独立的模型：OTel 和 `tracing` 只作为可选的 **Debug Sink** 桥接，桥接只放在 `ironside-devtools` 或 `ironside-protocol` 的可选 feature 中。
- 埋点处只做一次无锁的缓冲写入，不做格式化。宿主每帧排空缓冲一次，按全局顺序合并后分发给各个 Sink。
- **Agent Kernel** 在 **Debug Mode** 下复用现有 `KernelTraceObserver` 的挂接点，提供一个转发为 **Debug Event** 的观测器，不新增第二套内核钩子。

### 环节清单（首版）

| 层 | 环节 |
|---|---|
| reactivity | signal 写入、effect 运行、memo 重算、订阅增删 |
| kernel | 6 步管线各阶段、approval 裁决 |
| engine runtime | 挂载/卸载、重建（含原因）、焦点、pointer capture、事件派发与冒泡 |
| engine layout | 同步脏节点、Taffy 计算、hit test |
| engine scene | SceneBuilder 构建 |
| render-gpu / render-terminal | 帧编码、提交、重绘原因、CellBuffer 差量 |
| platform | 窗口事件、surface 变化、native island 生命周期 |
| widget | 控件内部状态切换（如虚拟列表视口变化） |
| plugins | 加载、capability 裁决、extension point 贡献 |
| protocol | 请求入口与出口 |

### 协议面

`ironside-protocol` 新增默认关闭的 `devtools` feature，在 MCP 上暴露以下能力。

**resources**（可以 `resources/subscribe`）：

| 资源 | 内容 |
|---|---|
| `ironside://debug/events` | **Debug Event** 增量流 |
| `ironside://debug/widget-tree` | **Widget Tree** 快照与增量 |
| `ironside://debug/frames` | 每帧阶段耗时摘要 |
| `ironside://debug/signals` | 响应式依赖图 |
| `ironside://debug/session` | 应用名、pid、各层开关、丢弃计数 |

**Semantic Tree** 和 **Action Log** 复用现有资源，不重复暴露。

**tools**：

- `debug/highlight`：在原应用里高亮某个节点。不进入 **Action** 管线，不推进 **Revision**。
- `debug/set_filter`：在运行时调整按层过滤。
- `debug/overlay`：开关 F12 叠层的各项显示。

### Inspector 身份与权限

- 新增 `Actor::Inspector`。内核给它固定授予只观测的 **Capability**：可以读 **Semantic Tree**、**Action Log** 和 **Debug Event** 流。
- 它发起的任何 **Action** 一律按 `PermissionDenied` 拒绝。上面那几个 devtools 工具不属于 **Action**，所以不受影响。

### 附着传输与发现

- 只有处于 **Debug Mode** 的桌面应用才会开启本机 MCP 端点：
  - macOS 和 Linux 使用 Unix socket，路径为 `<临时目录>/ironside/<pid>.sock`。
  - Windows 使用新增的 named pipe 传输，名称为 `\\.\pipe\ironside-<pid>`。
- 应用同时写一份发现文件，内容包括 pid、应用名、端点和启动时间。进程正常退出时删除这份文件；**Inspector** 列出应用时，会清理 pid 已经不存在的残留文件。
- 不使用 TCP，不引入 tokio。wasm 和移动端不开端点。

### 时间旅行

- **Inspector** 把附着后拿到的 **Action Log**（或 `.ironside-trace` 里的 **Action Log**）回放到自己持有的无头 **Agent Kernel** 副本中，复用现有的 NDJSON 回放入口。用户拖动 **Revision** 时，看到的是副本的 **Semantic Tree**，以及该 **Revision** 区间内的 **Debug Event**。
- 时间旅行要求 **Inspector** 能构造出同一个 **KernelApp**。所以库 API 由用户注册自己的 **KernelApp** 构造器；没有注册时，Actions 面板只能浏览日志，不能回放。

### `.ironside-trace` 格式

- 采用 NDJSON：首行是会话头（格式版本、应用名、各层开关），其后每行是一条带类型标签的记录，记录分为 **Debug Event**、**Action Log** 条目、帧摘要三类。
- 格式定义提供 JSON Schema，与现有 Contract-First 规范保持一致。

### F12 叠层

- 由宿主通过 ADR-0017 的 overlay stack 绘制，内容包括 FPS 与帧耗时、布局盒边框、重绘闪烁。
- 各渲染后端只上报 **Debug Event**，不新增依赖。
- 叠层数据来自宿主排空后的 **Debug Event**，不另开采集通道。

### 分阶段交付

| 阶段 | 内容 |
|---|---|
| 1 | `ironside-debug`、`ironside-devtools` 库骨架与 Debug Mode 装配入口、reactivity 与 engine runtime 的埋点、终端美化 Sink、`IRONSIDE_DEBUG`、零残留门禁、拓扑与包数量口径同步 |
| 2 | kernel、render、platform、widget、plugins、protocol 的埋点，F12 叠层 |
| 3 | protocol 的 `devtools` feature、`Actor::Inspector`、Unix socket 与 named pipe 端点、发现文件 |
| 4 | `ironside-inspector` 二进制的 TUI **Inspector**，包括 Elements 与高亮、Console 两个面板 |
| 5 | Performance、Actions（含时间旅行）、Signals 三个面板，`.ironside-trace` 录制与离线打开，Chrome Trace 导出，GPU 窗口版 **Inspector** |

## 测试决策

- **好的测试只断言外部可见的行为**：开启 **Debug Mode** 后，从某个入口能观测到哪些 **Debug Event**、哪些 MCP 资源内容；关闭后则什么都观测不到。不断言缓冲区内部布局，也不断言宏的展开形式。
- **主 seam：内存双工 MCP 加 `UiTestHarness`**。用 `UiTestHarness` 驱动一个开启 `debug` 的示例应用，再用现有的 `serve_stream` 内存双工以 `Actor::Inspector` 身份附着，断言以下行为：
  - 交互（点击、输入）之后，`ironside://debug/events` 依次出现预期层和环节的事件。
  - `debug/highlight` 不推进 **Revision**。
  - 任何 **Action** 都被拒绝。
  - 时间旅行回放得到的 **Semantic Tree** 与原应用在对应 **Revision** 时的一致。

  先例：otel 离线端到端 seam（基于 `serve_stream` 和内存导出器），以及 `UiTestHarness`。
- **次 seam 1：`ironside-debug` 的单元测试**，覆盖缓冲写满丢最旧、丢弃计数、按层过滤解析、多线程排空后的全局顺序。
- **次 seam 2：release 残留扫描门禁**，以 xtask 子命令的形式进入 CI，作为零残留承诺的唯一守卫。
- **Inspector UI**：TUI 面板用 **Terminal Renderer** 的 **CellBuffer** 快照测试，先例是 render-terminal 现有的单元格断言。
- **`.ironside-trace`**：录制 → 读取 → 导出的往返测试，并校验 JSON Schema；Chrome Trace 导出做结构校验。
- **传输**：Unix socket 与 named pipe 在各自平台上做附着冒烟测试；在 macOS 本机通过交叉 clippy 覆盖 Windows 的代码路径。
- **wasm**：`ironside-debug` 和开启 `debug` 的 A 档 crate 都纳入 wasm32 的 clippy 与 test 门禁。

## 不在范围内

- 断点、单步执行这类调试器能力。
- 让运行中的应用回退到历史 **Revision**。
- 逐像素的帧录制与回放。
- 远程或跨机器附着，以及 TCP、HTTP 附着。
- 移动端和 wasm 上的 **Inspector** 附着（这两端仍支持本地 **Debug Sink**）。
- Perfetto 原生 protobuf 格式。
- 在 **Inspector** 里修改 **Style** 或 **Signal** 值并实时生效。

## 补充说明

- **已确认：用户侧调试入口由 `ironside-devtools` 承接。** `ironside-ui` 保持 `publish = false`，只作为仓库内示例与 dogfooding 宿主，通过 `ironside-devtools` 的库 API 接入 Debug Mode，不自带另一套装配逻辑。
- 内核里已有的 `TraceDiagnostic` 专指 Trace Context 校验告警，与 **Debug Event** 无关，命名时注意不要混用。
