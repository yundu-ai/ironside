# 0018: WebAssembly 支持：无头层、浏览器界面与 WASI 组件

## 状态

已批准 - 2026-12-16。评审结论：6 个待决问题全部按推荐方案执行。

## 背景

用户要求 Ironside 支持 WebAssembly，范围包括三部分：无头层可以编译和运行、在浏览器里运行完整界面、把应用作为 WASI 组件运行。ADR-0013 第 6 条已经把「未来 WASM 嵌入」列为 Sans-I/O 内核的设计动因之一，但目前仓库里除了 `ironside-plugins`（宿主侧运行 Wasmtime 插件）之外没有任何 wasm 支持。

2026-12-16 在本机对每个 crate 跑了 `cargo check --locked`，结果如下：

| crate | `wasm32-unknown-unknown` | `wasm32-wasip2` |
| --- | --- | --- |
| `ironside-reactivity`、`ironside-core`、`ironside-kernel`、`ironside-engine`、`ironside-protocol`、`ironside-plugins`、`ironside-render-gpu` | 通过 | 通过 |
| `ironside-platform` | 通过（winit 有 web 后端） | 失败：winit 不支持该平台 |
| `ironside-render-terminal` | 失败：crossterm 的 `sys::position` 等 10 个错误 | 同左 |
| `ironside-ui` | 失败：因为依赖 `ironside-render-terminal` | 同左 |

编译通过不等于能运行。读代码发现以下几处在 wasm 上运行时会 panic 或卡死：

1. `KernelHandle::spawn`（`crates/kernel/src/handle.rs:175`）会创建操作系统线程，`.wait()` 用 `Condvar` 阻塞等待。在 `wasm32-unknown-unknown` 上创建线程会直接 panic，浏览器主线程也不允许阻塞。`semantic_surface` 和 `todo-agent` 都依赖这条路径。
2. GPU 初始化用 `pollster::block_on` 等待 `request_adapter`/`request_device`（`crates/render-gpu/src/renderer/pipeline.rs:155-175`）。浏览器主线程不能阻塞。
3. 浏览器里没有系统字体，`FontSystem::new()` 得到的是空字体库，文本会退化为等宽位图兜底字体，中文无法显示。
4. winit 0.30 的 web 后端没有文件拖放，也没有粘贴事件；在 `wasm32-unknown-unknown` 上调用 `std::time::Instant::now()` 会 panic。

## 决策

### 0. 定位：ironside 只负责跨端跨平台，不负责 web 端

ironside 不是 web 框架，不提供路由、SSR、DOM 渲染、CSS 或任何面向网站开发的能力，也不承诺浏览器端的 SEO、可访问 DOM 或与 HTML 页面混排。支持 wasm 是为了让同一份应用代码多一个运行目标。浏览器在这里只是一个 **Platform Host**，地位和 macOS、Windows、Linux、Android、iOS、HarmonyOS 宿主相同。

因此，浏览器相关的代码和依赖（`wasm-bindgen`、`web-sys`、`js-sys`、`wasm-bindgen-futures`）只在 wasm 必需时引入，并遵守三条约束：只在 `cfg(all(target_arch = "wasm32", target_os = "unknown"))` 下编译；只出现在 `ironside-platform` 的 `web` 模块、`ironside-render-gpu` 的异步初始化和 `ironside-ui` 的 `WebHost` 中；原生构建的依赖图里不会出现它们。

### 1. 三档支持

- **A 档：无头层。** `ironside-reactivity`、`ironside-core`、`ironside-kernel`、`ironside-engine`、`ironside-widget`，以及 `ironside-protocol` 中不依赖网络的 feature，必须同时支持 `wasm32-unknown-unknown` 和 `wasm32-wasip2`：既能编译，也能正确运行。
- **B 档：浏览器界面。** 在 `wasm32-unknown-unknown` 上，用 winit web 后端加 wgpu（WebGPU 优先，WebGL2 兜底）把完整界面画到一个 `<canvas>` 上。
- **C 档：WASI 组件。** 无头 `KernelApp` 加上 `ironside-protocol` 的 stdio MCP 和 `--json` CLI，编译为 `wasm32-wasip2` 的 `wasi:cli` 命令组件，可以在 wasmtime 等宿主中运行。

### 2. 单线程 Kernel 句柄（A 档的前提）

`ironside-kernel` 增加 `KernelHandle::local(kernel)`：在调用者所在线程上直接执行命令，返回的 `Future` 立即就绪，`.wait()` 不会阻塞。对外 API 与 `KernelHandle::spawn` 一致，`semantic_surface`、`WidgetSurfaceApp` 和协议适配层不需要区分两者。在 wasm 上，`spawn` 改为编译期不可用（`cfg`），避免运行时 panic。原生平台上两种都可以用。

### 3. 禁止在核心层直接读取系统时间和创建线程

第 1–3 层和 `ironside-widget` 不得调用 `std::time::Instant::now`、`SystemTime::now` 或 `std::thread::spawn`。时间一律由宿主传入（ADR-0016 的运行时时钟），浏览器宿主用 `performance.now()`。用 clippy 的 `disallowed-methods` 配置在门禁中强制执行。

### 4. 浏览器宿主（B 档）

- **位置**：按 ADR-0010，窗口与事件循环归 **Platform Host**。浏览器部分放在 `ironside-platform` 的 `web` 模块里（`cfg(target_arch = "wasm32")`），负责 canvas、winit web 事件循环（`spawn_app`），以及 winit 没有覆盖的 DOM 事件：粘贴、文件与文本拖放、剪贴板写入、IME 组字、窗口失焦。`ironside-ui` 增加 `WebHost`，与 `WinitHost` 对称。不新建 crate。
- **GPU 初始化**：`ironside-render-gpu` 增加异步构造函数，原生平台的同步构造函数保留并在内部调用它。浏览器宿主用 `wasm-bindgen-futures::spawn_local` 等待初始化完成后再挂载界面。
- **字体**：浏览器宿主不提供系统字体，由应用注册字体字节，并且测量端和绘制端共享同一份注册（与工单 35 合并）。Ironside 不内置任何字体。
- **不适用的能力**：在浏览器上，多窗口、**Native View Island**、托盘、原生菜单、窗口隐藏都返回明确的「不支持」结果，不会 panic。
- **终端渲染器**：`ironside-render-terminal` 中依赖 crossterm 的 `TerminalHost` 移到 `cfg(not(target_arch = "wasm32"))` 后面；纯内存 **CellBuffer** 在 wasm 上仍然可以使用。`ironside-ui` 对终端和桌面模块做相同处理。
- **红线说明**：浏览器宿主只把一个 `<canvas>` 和 DOM 输入事件当作 **Platform Host** 的管道，界面不使用 HTML 元素、CSS 或 DOM 布局来渲染。这符合 ADR-0013 第 8 条「官方核心与渲染器零 HTML/CSS/DOM/WebView」的本意，但需要在该条中写明（见待决问题 1）。

### 5. 对 ADR-0016 的修订

- **剪贴板**：浏览器读取剪贴板是异步的，而且只能在用户手势中触发。`Clipboard::read_text` 的返回值改为 `ClipboardText::Ready(Option<String>)` 或 `ClipboardText::Deferred`。返回 `Deferred` 时，宿主会在稍后用 `Ime::Commit` 送来粘贴文本。浏览器宿主监听 DOM 的 `paste` 事件来实现这一点。`write_text` 保持同步，失败时静默忽略。
- **拖放**：浏览器里拖入的文件没有路径。`DropPayload::Files(Vec<PathBuf>)` 改为 `Files(Vec<DroppedFile>)`，`DroppedFile` 包含 `name`、可选的 `path`、可选的 `size`，以及由宿主分配的 `handle`。文件内容由宿主通过异步 API 读取。浏览器可以直接从 `DataTransfer` 拿到 URL 和文本，所以 `DropPayload::Url`/`Text` 在浏览器宿主上首先实现；桌面平台仍按 ADR-0016 另开工单。

### 6. WASI 组件（C 档）

先实现 `wasi:cli` 命令形式：一个示例把 `KernelApp` 与 `ironside-protocol` 的 stdio MCP、`--json` CLI 编译成 `wasm32-wasip2` 组件，在 wasmtime 下运行时，`--json observe` 能输出 **Semantic Tree**。把 Kernel 作为库组件、通过 WIT 接口导出，不在本 ADR 范围内。

### 7. 门禁

`.agents/rules/ironside-architecture.md` 第 3 节和 `.github/workflows/ci.yml` 增加：

```bash
cargo clippy -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-ui --target wasm32-unknown-unknown --locked -- -D warnings
```

A 档的单元测试在 `wasm32-wasip2` 上用 wasmtime 运行（见待决问题 3）。

## 已定事项（评审记录）

1. **ADR-0013 红线措辞**：在 ADR-0013 第 8 条补充：浏览器 **Platform Host** 可以把 `<canvas>` 和 DOM 输入事件当作宿主管道，但界面不使用 HTML 元素、CSS 或 DOM 布局渲染。
2. **新增依赖**：同意引入 `wasm-bindgen`、`web-sys`、`js-sys`、`wasm-bindgen-futures`，范围按决策 0 限定。
3. **测试运行器**：门禁要求用 wasmtime CLI 作为 `wasm32-wasip2` 的 runner 跑 A 档测试；浏览器测试先作为手动验收。
4. **示例构建工具**：浏览器示例用 `wasm-bindgen-cli` 加一个最小的静态 HTML 页面，不引入 trunk 或 wasm-pack。
5. **验收范围**：阶段 6 的验收示例在浏览器上去掉托盘、多窗口、`rfd`、关闭时隐藏这几个桌面专属场景，其余场景都要在浏览器上跑通。
6. **字体**：浏览器示例在运行时按需下载一个子集化的 OFL 许可开源字体，不放进仓库。

## Considered Options

- **新建 `ironside-platform-web` crate**：把浏览器宿主与桌面宿主分开。放弃原因：ADR-0010 规定窗口与事件循环归 `ironside-platform`，winit 本身已经用同一套 API 覆盖 web，用 `cfg` 拆模块就够了，不需要改分层。
- **浏览器界面改用 DOM 渲染（像 Dioxus Web 那样）**：文本输入、无障碍和字体都由浏览器负责，工作量小。放弃原因：违反 ADR-0013 的零 HTML/CSS/DOM 红线，而且会出现第二套与 **RenderScene** 并行的渲染路径。
- **只做 A 档**：工作量最小。放弃原因：用户明确要求三档都做。

## Consequences

- 从工单 07 起，每个工单都要通过 wasm 门禁，避免以后集中返工。
- ADR-0016 的剪贴板和拖放类型在 0.5.0 发布前修订（决策 5）。
- 工单 10、11、26、27、28、29、35 的范围需要按本 ADR 调整，另新增 A/B/C 三档的实现工单。
- GLOSSARY 中 **Platform Host** 的定义补充「浏览器」宿主。
