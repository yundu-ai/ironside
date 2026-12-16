# ADR-003: 插件系统技术选型

## 状态

待定 - 需要 POC 验证 - 2026-09-22

## 背景

Ironside 插件系统支持多种加载方式，需要确定优先级和技术方案。

## 决策

### 1. 统一插件 API

所有插件类型共享同一套 Plugin API：

- Plugin ID/Metadata/Version
- Plugin Context/Host Services
- Extension Registry
- Lifecycle callbacks

### 2. 多种加载方式支持

| 加载方式        | 状态         | 说明                                  |
| --------------- | ------------ | ------------------------------------- |
| Static (编译期) | **优先支持** | 内建插件、Renderer、Platform Provider |
| WASM / WASI     | POC 验证     | 受限第三方插件                        |
| Native Dynamic  | 后期可选     | 可信插件，高权限                      |

### 3. 首批支持的插件类型（P0）

1. **Command/Workflow Plugin** - 命令和工作流扩展
2. **Theme/Asset Plugin** - 主题和资源扩展
3. **受限 UI Extension** - Widget 和组件工厂

### 4. WASM 评估要点

在 POC 完成前不承诺具体方案：

| 验证项              | 目标平台              |
| ------------------- | --------------------- |
| WASM Runtime 可用性 | Windows, macOS, Linux |
| WASM Runtime 可用性 | Android, iOS          |
| WASM Runtime 可用性 | HarmonyOS             |
| WASM Runtime 可用性 | Terminal              |
| 体积开销            | < 5MB 压缩            |
| 启动延迟            | < 100ms               |
| Host Import 安全性  | 权限边界清晰          |

### 5. 能力权限模型

采用 Capability-based Security：

- Default Deny（默认拒绝）
- 插件声明请求
- 宿主显式授权
- 运行时可撤销

### 6. 不采用的方案

- Cargo Feature ≠ 运行期插件
- Rust Trait Object ≠ 跨动态库稳定 ABI
- HTML/CSS/DOM/WebView ≠ Ironside UI 实现

## 待 POC 决定的事项

1. **首版插件执行环境**
   - WASM/WASI 方案
   - WASI 版本和 Component Model

2. **WASM Runtime 选择**
   - wasmtime / wasmer / wax 等
   - 移动端可用性验证

3. **Native Dynamic Plugin**
   - 是否支持
   - C ABI 或函数表方案

4. **插件包格式**
   - TOML vs JSON vs other
   - 签名和验证方案

## 实施计划

### Phase 1 (立即)

1. `ironside-plugin-api` - 最小版本化协议
2. `ironside-plugin-manifest` - 清单和版本模型
3. `ironside-plugin-runtime` - 生命周期管理

### Phase 2 (POC)

1. Static Plugin Loader 实现
2. Capability 权限模型
3. Extension Registry

### Phase 3 (POC)

1. WASM/WASI Runtime 集成
2. Host Import 权限边界
3. 目标平台验证

## 参考

- Ironside Architecture v0.3.0 第 6 章
