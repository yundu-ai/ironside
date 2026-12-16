# 阶段 3C：基于 Semantic Tree 确定性投影的系统原生无障碍桥接

**Status:** ready-for-agent

---

## 问题陈述

阶段 1–2 已确立 **Semantic Tree** 作为 AI Agent、无头自动化、终端降级与无障碍投影的单一语义真相源（`ADR-0013`、`ADR-0014`），并在 `crates/core/src/a11y.rs` 提供了初版 `AccessibilityTree::from_semantic_tree` 骨架。但审视当前从 **Semantic Tree** 到操作系统原生辅助技术（macOS VoiceOver、Windows UI Automation / NVDA / Narrator、Linux AT-SPI 2 / Orca，以及移动端与鸿蒙屏幕朗读）的完整链路，仍存在五类核心缺口：

1. **稳定节点身份缺失与全树重建焦点抖动**：`SemanticTreeBuilder` 在每次 **Action** 提交后按遍历顺序从 `1` 重分配临时 `NodeId`（如 `TodoKernelApp::project_semantic_tree` 删除首项后其余待办项 `NodeId` 整体前移）。当前 `AccessibleNode::from_semantic_node` 直接以 `WidgetId(node.id.value())` 充当无障碍 ID，且缺少增量差分协议，导致列表增删时读屏软件焦点错跳与全树重读抖动。
2. **语义投影与几何绑定不完整**：现有 `a11y.rs` 尚未绑定 **Layout Tree** 产出的 **Computed Geometry**（`bounds` 恒为 `Rect::zero()`）；将 `Heading`/`Status`/`Alert` 均折叠为 `Role::Label`，将 `Video`/`Audio`/`MediaTrack`/`VectorGraphic`/`Canvas` 全部折叠为 `Role::Image`；缺少 `busy`、`heading_level`、`LiveRegionPoliteness`、可执行动作集合，以及 `KernelSurface` 中原生 **Approval** 审批面板与 `last_notice` 实时通知的投影。
3. **缺少从 `SemanticKey` 到 `ComputedGeometry` 的低侵入反查链路**：`crates/engine/src/semantic_surface/mapper.rs` 仅对交互按钮/复选框/输入框使用 `WidgetNode::keyed_component`，而容器、标题、媒体、**ViewOverride** 与 `ApprovalPanel` 未在 **Widget Tree** 附着 **SemanticKey**，导致无法在零平行状态前提下为全部无障碍节点回填精确布局矩形与同步焦点。
4. **桌面原生无障碍适配器与辅助操作回流缺失**：`crates/platform` 尚未接入 AccessKit（`accesskit` / `accesskit_winit`），`WinitHost` 未遵循“初始隐藏窗口 → 挂载 `Adapter` → 显示窗口 → `process_event` 前置”的初始化与焦点同步时序；读屏软件发出的 `Focus`、`Click`、`SetValue`、`Increment`/`Decrement`、`Expand`/`Collapse` 辅助操作亦未统一路由至 **Agent Kernel** 的 **Action** / **EditLease** / **Approval** 管线。
5. **缺少面向移动端与鸿蒙（3B）的跨边界契约与离线测试 Seam**：`AppController` 尚无平台无关的无障碍快照导出、增量拉取与辅助动作注入钩子；CI 亦缺少无需真实启动 VoiceOver / NVDA / Orca 的全链路离线无障碍协议测试 Seam。

## 解决方案

严格遵守 `ADR-0013`、`ADR-0014` 与 `.agents/rules/ironside-architecture.md` 的 11 包五层单向依赖红线，以 **Semantic Tree** 为唯一语义真相源、以 **Layout Tree** 为唯一几何真相源，构建零平行状态的跨平台无障碍桥接：

1. **核心纯数据投影、稳定 ID、增量差分与跨端 DTO（第 2 层 `ironside-core`）**：
   - 保持 `ironside-core` 零图形、零窗口、零 AccessKit 依赖；为 `geometry::Rect` 补充 `Serialize`/`Deserialize`（及可选 `schema` 特征下的 `JsonSchema`）。
   - 将 `crates/core/src/a11y.rs` 拆分为 `crates/core/src/a11y/{mod,projection,diff,dto,tests}.rs`：
     - 引入基于 **SemanticKey** 确定性 64-bit 哈希（FNV-1a 非零 + 建树期线性探测避碰）的稳定 `A11yNodeId(pub u64)`，跨 **Revision** 与列表增删保持身份稳定；
     - 完整映射 8 大标准语义族（保留 `heading_level`、`LiveRegionPoliteness`、`disabled`/`checked`/`selected`/`expanded`/`readonly`/`busy`/`modal` 与推导 `supported_actions`），融合 **MediaTrack** 当前时间轴 WebVTT 字幕摘要与 **VectorGraphic** 标题/描述，并将 `pending_approvals` 与 `last_notice` 确定性投影为保留命名空间 `_ironside/*` 合成无障碍子树；
     - 实现确定性增量差分 `AccessibilityTree::diff(prev, next) -> AccessibilityTreeUpdate`（仅输出新增/变更节点、移除节点列表、根与焦点变更及 `LiveAnnouncement` 播报列表，严格满足无孤儿与父子同步约束，空变更自动短路）；
     - 冻结平台无关且可 `Serialize`/`Deserialize`（可选 `JsonSchema` Draft 2020-12）的 `A11ySnapshotDto`、`A11yTreeUpdateDto` 与 `A11yActionRequestDto`，直接服务阶段 3B 移动端与鸿蒙桥接。
2. **语义键几何绑定与辅助操作治理分发（第 3 层 `ironside-engine`）**：
   - 在 `WidgetNode` / `Widget` 增加轻量可选 `semantic_key: Option<SemanticKey>`（默认 `None`，向后兼容）；`semantic_surface::mapper` 与 `ApprovalPanel` 为每个语义对应节点（含 `ViewOverride` 产出）自动加注 **SemanticKey**。
   - 新增 `crates/engine/src/semantic_surface/a11y/`：`SemanticA11yProjector` 一次遍历 **Widget Tree** 与 **Layout Tree** 回填 **Computed Geometry** 并维护上一帧基线输出最小增量；`SemanticA11yDispatcher` 将全部辅助操作映射为人类 **Actor**（默认 `Actor::human("local-user").with_session("a11y")`）的类型化 **Action**、**Approval** 裁决与 **EditLease** 租约管理，与键鼠操作共享同一 **Capability**、乐观并发与 **Action Log** 管线。
3. **桌面 AccessKit 平台适配（第 4 层 `crates/platform`）**：
   - 通过可选 Cargo feature `a11y-accesskit` 隔离 `accesskit = "=0.25.0"` 与 `accesskit_winit = "=0.34.0"`（严守 workspace `rust-version = "1.85"` 与 `winit 0.30` 兼容；零 C 系统库依赖）。
   - 提供平台无关 `AccessibilityHost` Trait 与离线 `MockAccessibilityHost`；在 `a11y-accesskit` 下实现纯无窗口转换器 `to_accesskit_update`（逻辑→物理像素 `Rect` 换算、`accesskit::TreeInfo`、`TreeId::ROOT`）与 `from_accesskit_action`，以及遵循初始隐藏窗口时序的 `WinitAccessKitAdapter`。
4. **桌面宿主与移动端控制器装配（第 5 层 `crates/ui`）**：
   - 在 `DesktopApp` 维护增量无障碍桥接状态；在 `WinitHost`（启用 `a11y-accesskit` 时）扩展 `DesktopWakeEvent` 承接 `accesskit_winit::Event`，落实“初始隐藏 → 创建 Adapter → 显示窗口 → `process_event` 前置 → 激活态增量推送 + 读屏动作回流”全闭环。
   - 在 `AppController` 暴露 `export_a11y_snapshot`、`take_a11y_update` 与 `dispatch_a11y_action` 钩子，与阶段 3B（`AppController::start_with_kernel` 及前后台 **EditLease** 回收）平滑衔接。

## User Stories

### 零平行状态投影与无障碍浏览体验

1. 作为依赖屏幕朗读器（VoiceOver / NVDA / Orca）的桌面用户，我希望应用启动后即可正确朗读文档地标、标题层级、列表项、按钮、复选框、输入框、**VectorGraphic** 标题/描述、音视频当前 **MediaTrack** 字幕与原生 **Approval** 审批面板，并在界面局部变更时焦点稳定不抖动。
2. 作为正在编辑待办输入框的读屏用户，我希望当辅助技术将焦点移入输入框时自动获取软性 **EditLease** 保护草稿不被并发 AI Agent 覆盖，且当后台 AI Agent 触发高风险 **Approval** 挂起时通过 `LiveRegionPoliteness::Assertive` 及时听到审批播报并可直接按键激活“批准”或“拒绝”。

### 统一治理、跨平台与可测试架构

3. 作为架构与跨端开发者，我希望 `ironside-core` 保持零重依赖、`crates/platform` 仅单向依赖 `ironside-core` + `winit` + 可选 AccessKit（第 4 层零横向依赖），且所有读屏辅助操作都以人类 **Actor** 归因进入 **Agent Kernel** 留下完整 **Action Log** 审计轨迹。
4. 作为移动端与鸿蒙宿主集成者（3B），我希望直接通过 `AppController` 拉取受 JSON Schema Draft 2020-12 约束的 `A11ySnapshotDto`/`A11yTreeUpdateDto` 并回传 `A11yActionRequestDto`，无需在原生壳中平行维护无障碍树状态。
5. 作为 CI 工程师，我希望在不启动真实操作系统读屏软件的无头环境下，通过离线测试 Seam 完整验证 8 大语义族投影、增量差分、真实 `accesskit::TreeUpdate` 合法性以及模拟读屏操作驱动 `TodoKernelApp` 的全链路闭环。

## 实现决策

### 1. `accesskit` / `accesskit_winit` 版本、MSRV 与三目标交叉编译分析

经核验 `crates.io` 索引及各子包 `Cargo.toml`，工作区当前基线为 `edition = "2024"`、`rust-version = "1.85"`、`winit = "0.30"`（锁于 `0.30.13`）：

| 依赖包 | 锁定版本 | MSRV | 底层平台实现与依赖特性 | 三目标交叉 `clippy` / C 依赖结论 |
|---|---|---|---|---|
| `accesskit` | `=0.25.0` | `1.85` | 纯 Rust `no_std + alloc` 数据协议（注：`0.25.1+` 将 MSRV 升至 `1.87`） | 全目标 100% 纯 Rust；注意使用 `TreeInfo`（`Tree` 已弃用）与 `Action::Click` |
| `accesskit_winit` | `=0.34.0` | `1.85` | 适配 `winit >= 0.30.5` + `rwh_06`（注：`0.34.1+` 将 MSRV 升至 `1.87`） | 通过 `default-features = false` 仅按桌面目标启用所需特性，避免污染移动端 |
| `accesskit_macos`（传递） | `0.27.0` | `1.85` | 纯 Rust `objc2 0.5` + `objc2-app-kit 0.2`（动态链接 AppKit） | 零 C 编译工具链；与 `crates/platform` 既有 `objc2 0.6` 并存且不交叉暴露类型 |
| `accesskit_windows`（传递） | `0.35.0` | `1.85` | 纯 Rust `windows 0.62` Win32 UI Automation COM 接口 | `cargo clippy --target x86_64-pc-windows-msvc` 仅 `check` 不链接，零 MSVC/C 依赖 |
| `accesskit_unix`（传递） | `0.23.0` | `1.85` | 默认 `async-io` + 纯 Rust `zbus 5.5` + `atspi 0.29`（直连 D-Bus） | **零 `libatk`/`libgtk`/`libdbus` C 库依赖**，不绑定 `tokio`；Linux 交叉 `clippy` 安全 |

**Cargo feature 策略**：在 `crates/platform/Cargo.toml` 定义可选 feature `a11y-accesskit = ["dep:accesskit", "dep:accesskit_winit"]`，并在 `crates/ui/Cargo.toml` 透传 `a11y-accesskit = ["ironside-platform/a11y-accesskit"]`。在 `crates/platform/Cargo.toml` 显式配置 `accesskit_winit` 启用桌面所需特性（`default-features = false, features = ["accesskit_unix", "async-io", "rwh_06", "winit/x11", "winit/wayland"]`）。该隔离既保障默认极简编译与移动端无冗余依赖，又确保在启用 `--features a11y-accesskit` 时三目标 `clippy -D warnings` 100% 通过。

### 2. 五层依赖与模块拓扑规划（单文件严格 ≤ 500 行）

```text
第 2 层 crates/core/src/a11y/          # 零重依赖：纯数据投影、稳定 ID、差分算法与序列化 DTO
├── mod.rs                             # Role、State、A11yNodeId、AccessibleNode、AccessibilityTree（≤ 320 行）
├── projection.rs                      # 8 大语义族 + Approval + MediaTrack + VectorGraphic 确定性投影（≤ 380 行）
├── diff.rs                            # AccessibilityTreeUpdate 最小增量差分 + LiveAnnouncement（≤ 260 行）
├── dto.rs                             # A11ySnapshotDto / A11yTreeUpdateDto / A11yActionRequestDto（≤ 260 行）
└── tests.rs                           # 稳定 ID 碰撞、8 大族投影、增量无孤儿与序列化单测

第 3 层 crates/engine/src/semantic_surface/a11y/   # 绑定 ComputedGeometry 并路由辅助动作至 Agent Kernel
├── mod.rs                             # SemanticA11yProjector、WidgetTree 矩形采集与焦点同步（≤ 280 行）
├── actions.rs                         # SemanticA11yDispatcher（Action + Approval + EditLease，≤ 320 行）
└── tests.rs                           # 矩形回填、EditLease 获取/释放与动作路由单测

第 4 层 crates/platform/src/a11y/      # 仅依赖 ironside-core + winit + 可选 accesskit（零引擎依赖）
├── mod.rs                             # AccessibilityHost Trait、MockAccessibilityHost（≤ 180 行）
├── convert.rs                         # #[cfg(feature = "a11y-accesskit")] 纯函数 TreeUpdate/ActionRequest 双向转换（≤ 380 行）
├── winit_adapter.rs                   # #[cfg(feature = "a11y-accesskit")] WinitAccessKitAdapter 生命周期封装（≤ 220 行）
└── tests.rs                           # 无窗口 TreeUpdate 结构与 ActionRequest 解码单测

第 5 层 crates/ui/src/                 # 桌面宿主与移动端控制器装配
├── desktop_host/{mod,winit_host,a11y}.rs  # DesktopApp 增量状态 + WinitHost 初始隐藏/激活/事件桥接
└── app_controller.rs                  # export_a11y_snapshot / take_a11y_update / dispatch_a11y_action 钩子
```

### 3. 核心数据契约、差分结构与移动端/鸿蒙 DTO 草案（`ironside-core`）

所有对外传输 DTO 均采用 `#[serde(deny_unknown_fields)]` 与 `snake_case` 命名，并在 `feature = "schema"` 下派生 `schemars::JsonSchema`（遵循 `ADR-0014` JSON Schema Draft 2020-12 契约规范）：

```rust
// crates/core/src/a11y/mod.rs & diff.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct A11yNodeId(pub u64); // 稳定非零 ID，由 SemanticKey 确定性派生

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum A11yActionKind {
    Focus,
    Blur,
    Click,
    SetValue,
    Increment,
    Decrement,
    Expand,
    Collapse,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LiveAnnouncement {
    pub node_id: A11yNodeId,
    pub semantic_key: SemanticKey,
    pub politeness: LiveRegionPoliteness,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityTreeUpdate {
    pub revision: Revision,
    pub is_full_tree: bool,
    pub root_id: Option<A11yNodeId>,
    pub focus_id: Option<A11yNodeId>,
    pub focus_changed: bool,
    pub scale_factor: f32,
    pub updated_nodes: Vec<AccessibleNode>,
    pub removed_nodes: Vec<A11yNodeId>,
    pub live_announcements: Vec<LiveAnnouncement>,
}

// crates/core/src/a11y/dto.rs（面向阶段 3B 移动端 / 鸿蒙与 C-FFI JSON 桥接）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11ySnapshotDto {
    pub revision: Revision,
    pub scale_factor: f32,
    pub root_id: Option<A11yNodeId>,
    pub focus_id: Option<A11yNodeId>,
    pub nodes: Vec<A11yNodeDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11yTreeUpdateDto {
    pub revision: Revision,
    pub is_full_tree: bool,
    pub scale_factor: f32,
    pub root_id: Option<A11yNodeId>,
    pub focus_id: Option<A11yNodeId>,
    pub focus_changed: bool,
    pub updated_nodes: Vec<A11yNodeDto>,
    pub removed_nodes: Vec<A11yNodeId>,
    pub live_announcements: Vec<LiveAnnouncement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum A11yActionPayload {
    Text { value: String },
    Numeric { value: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct A11yActionRequestDto {
    pub target_id: Option<A11yNodeId>,
    pub target_key: Option<SemanticKey>,
    pub action: A11yActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<A11yActionPayload>,
}
```

### 4. 核心投影规则、稳定 ID 与差分算法不变量

#### 4.1 稳定 `A11yNodeId` 与保留合成命名空间

- **确定性 ID 派生**：`A11yNodeId::from_semantic_key(key: &SemanticKey)` 使用固定偏移量的 64-bit FNV-1a 哈希，将 `0` 折叠为 `1` 以保证全局非零；在单次 `AccessibilityTree` 构建中以 `BTreeMap<A11yNodeId, SemanticKey>` 校验并在极罕见哈希冲突时按顺序步进探测并稳定记录映射。只要 **SemanticKey** 不变（即使 `SemanticTreeBuilder` 重新分配内部 `NodeId`），节点在无障碍树中的 `A11yNodeId` 绝对不变，彻底消除焦点抖动。
- **保留合成命名空间 `_ironside/*`**：原生 **Approval** 面板与状态提示不属于应用业务模型，为避免篡改 `KernelApp::project_semantic_tree` 的语义真相源，由投影器挂接到根文档子节点尾部：
  - `_ironside/approvals`（`Role::Region`，`LiveRegionPoliteness::Assertive`，标题 `"待人工审批 (N)"`）
  - `_ironside/approvals/approval:{id}`（`Role::Group`，描述含 `approval.id` 与 `impact_summary`）
  - `_ironside/approvals/approval:{id}/approve`（`Role::Button`，标签 `"批准"`，`supported_actions: [Focus, Click]`）
  - `_ironside/approvals/approval:{id}/reject`（`Role::Button`，标签 `"拒绝"`，`supported_actions: [Focus, Click]`）
  - `_ironside/notice`（`Role::Status`，`LiveRegionPoliteness::Polite`，仅在 `last_notice` 非空时存在）

#### 4.2 8 大标准语义族完整映射要点

| 语义族 | 核心 `SemanticRole` → 无障碍 `Role` 精细化映射 | 关键属性与摘要规则 |
|---|---|---|
| 文档与地标 | `Document`→`Window`、`Header`→`Banner`、`Footer`→`ContentInfo`、`Nav`→`Navigation`、`Main`→`Main`、`Aside`→`Complementary`、`Heading`→`Heading`、`Paragraph`→`Paragraph`、`Region`/`Section`→`Region`、`Article`→`Article`、`Figure`→`Figure`、`Figcaption`→`Label`、`Separator`→`Separator` | 透传 `heading_level`（缺省默认 2）；根文档作为无障碍树根 |
| 文本与内联 | `Text`/`Emphasis`/`Strong`/`Time`/`Badge`→`Text`、`Code`/`Pre`→`Code`、`Quote`→`Blockquote`、`Link`→`Link` | 保留 `label`/`value` 文本与链接 `Click` 动作 |
| 结构化数据 | `List`/`DescriptionList`→`List`、`ListItem`→`ListItem`、`Table`→`Table`、`Grid`→`Grid`、`Row`→`Row`、`Cell`→`Cell`、`ColumnHeader`→`ColumnHeader`、`RowHeader`→`RowHeader`、`Tree`→`Tree`、`TreeItem`→`TreeItem` | 保持树项 `expanded`/`selected` 状态与稳定行键 |
| 表单与交互控件 | `Form`→`Form`、`Button`→`Button`、`TextInput`→`TextInput`、`TextArea`→`TextField`（多行）、`Checkbox`→`CheckBox`、`Radio`→`Radio`、`Switch`→`Switch`、`Select`/`Combobox`→`Combobox`、`Option`→`ListItem`、`Slider`→`Slider`、`SpinButton`→`SpinButton`、`Progress`→`ProgressBar`、`Meter`→`Meter`、`DateTime`/`Color`/`FilePicker`→`TextField` | 映射 `disabled`/`checked`/`readonly`/`selected`/`value` 及 `Focus`/`Click`/`SetValue`/`Increment`/`Decrement` |
| 浮层与实时通知 | `Dialog`/`Popover`→`Dialog`、`AlertDialog`→`AlertDialog`、`Tooltip`→`Tooltip`、`Menu`→`Menu`、`MenuItem`→`MenuItem`、`TabList`→`TabList`、`Tab`→`Tab`、`TabPanel`→`TabPanel`、`Disclosure`→`Disclosure`、`Status`→`Status`、`Alert`→`Alert` | `Status` 默认至少 `Polite`，`Alert`/`AlertDialog` 默认至少 `Assertive`；透传 `modal`/`expanded` |
| 音视频与 **MediaTrack** | `Image`→`Image`、`Video`→`Video`、`Audio`→`Audio`、`MediaTrack`→`Status`（活跃字幕轨道默认 `Polite`） | `description` 优先合并 `node.description` 与 `MediaMetadata::fallback_summary`（含播放状态、时间戳及当前命中的 WebVTT 字幕文本） |
| 矢量与画布 | `VectorGraphic`→`GraphicsObject`、`Canvas`→`Canvas` | `VectorGraphic` 标签优先 `node.label` 回退 `vg.title`，描述融合 `vg.description` 与带 `label` 图元摘要；`Canvas` 回退 `fallback_description` |
| 宿主与自定义 | `NativeIsland`→`Group`、`Custom`→`Group` | 回退 `fallback_summary`；`NativeIsland` 保留宿主类型与标题摘要 |

> **既有测试对齐说明**：`crates/protocol/tests/semantic_and_schema_contracts.rs` 第 273 行此前断言 `Video` 节点投影为 `Role::Image`。随 8 大语义族精细化映射（`Video` → `Role::Video`），Issue 01 实施时将同步更新该断言，并保持既有 `AccessibilityTree::from_semantic_tree` 与 `get_by_semantic_key` 公共签名向后兼容。

#### 4.3 增量差分算法不变量（`AccessibilityTreeUpdate`）

- **全量触发条件**：`previous.is_none()` 或 `previous.root_id != next.root_id` 或宿主显式请求全量（应对 AccessKit `InitialTreeRequested`）。
- **最小增量计算**：
  1. 仅比对 `prev.nodes` 与 `next.nodes`：`updated_nodes` 仅包含新增节点，以及任意可观察字段（`role`/`label`/`value`/`description`/`state`/`bounds`/`children`/`supported_actions`）发生变化的节点（含 `children` 列表改变的父节点）；
  2. `removed_nodes` 仅包含存在于 `prev.nodes` 但不在 `next.nodes` 的 ID，且严禁出现在 `updated_nodes` 中；
  3. 当 `focus_id` 变化、或 `updated_nodes` / `removed_nodes` / `live_announcements` 非空时产出更新；全空返回 `is_empty() == true`，宿主跳过 `adapter.update_if_active` 避免空推；
  4. **无孤儿不变量**：`updated_nodes` 中每个非根节点，其父节点必在旧树中不变或同在 `updated_nodes` 中且 `children` 包含该节点；`focus_id` 若为 `Some(id)` 则必存在于 `next.nodes`（否则回退至 `root_id`）。

### 5. `WinitHost` AccessKit 生命周期、辅助操作路由与阶段 3B 衔接

- **窗口初始化严格时序（避免 `accesskit_winit` panic）**：
  1. `WinitRunner::resumed` 使用 `Window::default_attributes()...with_visible(false)` 创建不可见窗口；
  2. 初始化 `GpuRenderer` 与 `DesktopApp`（完成首帧 Taffy 布局）；
  3. 仅在启用 `a11y-accesskit` 时调用 `WinitAccessKitAdapter::new(event_loop, &window, proxy)`，内部调用 `accesskit_winit::Adapter::with_event_loop_proxy`；
  4. 调用 `window.set_visible(true)` 显示窗口并请求首帧重绘。
- **事件前置与坐标换算**：
  - `window_event` 入口第一时间执行 `adapter.process_event(&window, &event)`，确保 `WindowEvent::Focused(bool)` 与缩放变更先于应用逻辑通知 AccessKit；
  - 几何矩形统一按 `scale_factor` 将 **Computed Geometry** 逻辑矩形 `(x, y, width, height)` 换算为 AccessKit 窗口内容区物理像素 `accesskit::Rect { x0: x * s, y0: y * s, x1: (x + w) * s, y1: (y + h) * s }`。
- **辅助操作到 `AgentKernel` 的统一映射**：

| 辅助操作（`A11yActionKind` / AccessKit `Action`） | 语义路由与治理行为 |
|---|---|
| `Focus`（`Action::Focus`） | 释放旧可编辑节点的 **EditLease** → 同步 `Runtime::set_focus` 与焦点信号 → 若目标为 `TextInput`/`TextArea` 则以人类 **Actor** 获取/续期 **EditLease** |
| `Blur`（`Action::Blur`） | 释放目标 **EditLease** 并清除对应焦点 |
| `Click`（`Action::Click`） | 命中 `_ironside/approvals/approval:{id}/{approve,reject}` 时调用 `KernelHandle::decide_approval`；命中已写草稿的 `TextInput` 时提交其首个绑定并清草稿；其余节点构造带 `expected_revision` 的 `ActionRequest` 提交至 **Agent Kernel** |
| `SetValue(text)`（`Action::SetValue`） | 对 `TextInput`/`TextArea` 获取/续期 **EditLease** 并更新草稿（如有 `trigger == "change"` 绑定则即时派发）；对值控件（`Slider`/`Combobox`/`SpinButton`）注入值参数提交 **Action** |
| `Increment` / `Decrement` | 解析目标数值控件步进值并提交对应 `ActionBinding`；无绑定时返回结构化 `UnsupportedAction` |
| `Expand` / `Collapse` | 查找匹配 `trigger`（`expand`/`collapse`）或首个 `ActionBinding` 提交至 **Agent Kernel**；无绑定返回 `UnsupportedAction` |

- **与阶段 3B（移动端 `AppController` 接入 **Agent Kernel**）的无缝衔接**：
  - 3B 规划在 `AppController` 新增 `start_with_kernel`、切后台 `clear_focus()` + `release_active_leases()` 及 C-FFI `ironside_string_free`。
  - 3C 在 `AppController` 暴露的 `export_a11y_snapshot`、`take_a11y_update` 与 `dispatch_a11y_action` 直接复用同一 `KernelSurfaceSync` 与 `DesktopApp` 实例；当移动端应用切入后台清理焦点并释放 **EditLease** 时，下一次增量自然反映焦点清空，无需任何独立无障碍状态机；3B 后续仅需按既有 `ironside_string_free` 内存契约将这三个钩子以 JSON 形态透出至 Swift/Kotlin/ArkTS 即可对接 iOS VoiceOver、Android TalkBack 与鸿蒙屏幕朗读。

## 测试决策

- **好测试标准**：只验证外部可观察协议契约——无障碍树角色/状态/矩形、最小增量差分、真实 `accesskit::TreeUpdate` 结构与物理坐标、JSON Schema Draft 2020-12 校验，以及 **Agent Kernel** 的 **Revision** 与 **Action Log**；不绑定内部哈希表实现细节。
- **离线无障碍协议测试 Seam（100% 离线，无需 VoiceOver / NVDA / Orca 或真实窗口）**：
  1. **Seam ① — 全族投影 + 布局几何 + 最小增量与 `accesskit::TreeUpdate` 验证**：构建覆盖 8 大语义族、**MediaTrack** 当前字幕、**VectorGraphic** 标题/描述与原生 **Approval** 面板的 **Semantic Tree**，运行真实 `Runtime` + `LayoutTree` 计算非零 **Computed Geometry**，验证 `AccessibilityTreeUpdate`（以及 `--features a11y-accesskit` 转换后的真实 `accesskit::TreeUpdate`）无孤儿、父子一致、物理坐标精确、未变节点不重发，且 `A11ySnapshotDto` / `A11yTreeUpdateDto` / `A11yActionRequestDto` 通过 Draft 2020-12 meta-schema 与实例校验。
  2. **Seam ② — 焦点迁移、列表增删防抖与审批 `LiveRegion` 播报验证**：在 `TodoKernelApp` 上连续触发焦点移动、删除首条待办（验证剩余条目 `A11yNodeId` 保持不变）、由 AI Agent 触发高风险 `todo.delete` 进入挂起 **Approval**，断言增量仅含变更子树且生成 `LiveRegionPoliteness::Assertive` 审批播报。
  3. **Seam ③ — 模拟读屏操作回放驱动真实 `TodoKernelApp` 端到端闭环**：以 `MockAccessibilityHost` + `DesktopApp`（及 `AppController` 移动端钩子）按序回放读屏操作：`Focus("todo/input")`（断言获取 **EditLease** 且并发 Agent 写冲突受保护）→ `SetValue("买牛奶")` → `Click("todo/input")`（触发 `todo.add`）→ `Click("todo/list/item:1/toggle")`（触发 `todo.toggle`）→ AI Agent 请求 `todo.delete` 挂起后 `Click("_ironside/approvals/approval:1/approve")` 裁决批准；断言每次操作均推进 **Revision** 并以人类 **Actor** 归因写入 **Action Log**。

## Out of Scope

- iOS `UIAccessibilityElement` / Android `AccessibilityNodeProvider` / 鸿蒙 `ArkUI AccessibilityProvider` 的平台原生语言（Swift/Kotlin/ArkTS）绑定代码实现（归属阶段 3B 后续原生壳接入，本阶段冻结 `ironside-core` DTO 契约与 `AppController` Rust 钩子）
- 文本选区精细光标范围（`TextSelection` / `TextRun` 逐字字符边界数组）与富文本内联字符级朗读
- 面向 **Native View Island** 内部子树的跨框架无障碍子树嫁接（保留 `NativeIsland` 容器节点与边界摘要，子控件继续由宿主 OS 原生无障碍接管）
- **Terminal Renderer** 终端屏幕朗读桥接（终端已有确定性文本降级与系统终端模拟器自带朗读）

## 工程门禁与开放确认项

- **必跑质量门禁**（默认与 `--features a11y-accesskit` 双组合全覆盖）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --features ironside-ui/a11y-accesskit --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --features ironside-ui/a11y-accesskit --locked --target x86_64-unknown-linux-gnu -- -D warnings`
  - `cargo clippy --workspace --all-targets --features ironside-ui/a11y-accesskit --locked --target x86_64-pc-windows-msvc -- -D warnings`
  - `cargo test --workspace --locked` 与 `cargo test --workspace --features ironside-ui/a11y-accesskit --locked`
  - `cargo build -p ironside-ui --examples --locked` 与 `cargo build -p ironside-ui --examples --features a11y-accesskit --locked`
  - 全仓新增与修改生产源文件严格 ≤ 500 行。
- **待评审确认的开放问题**：
  1. **`a11y-accesskit` feature 默认开关策略**：推荐在 `crates/platform` 与 `crates/ui` 先作为可选 feature（默认关闭，CI 同步检验开启态）以保持移动端与极简构建零额外依赖；还是在 `ironside-ui` 的桌面默认 feature 中直接开启？
  2. **AccessKit 版本锁定与 MSRV 策略**：推荐锁定 `accesskit = "=0.25.0"` + `accesskit_winit = "=0.34.0"` 以严守 workspace `rust-version = "1.85"`；还是顺带将 workspace MSRV 提升至 `1.87` 以跟踪 `0.25.2` / `0.34.3`？
  3. **既有契约测试 `Video` 角色对齐**：`crates/protocol/tests/semantic_and_schema_contracts.rs` 第 273 行当前断言 `Video` 投影为 `Role::Image`，确认随 8 大族精细映射升级为 `Role::Video`？
  4. **输入框 `SetValue` 后提交语义**：倾向 `SetValue` 仅更新草稿并续期 **EditLease**、由显式 `Click`（或键盘 `Enter`）触发 `todo.add` 等提交动作（符合 VoiceOver/NVDA 习惯）；还是允许带 `submit: true` 标志一步提交？

## 已批准决策记录（2026-12-16）

维护者已全部按推荐默认值批准进入 `ready-for-agent`：
1. `a11y-accesskit` 在 `crates/platform` 与 `crates/ui` 保持默认关闭可选 feature，并在 CI 中同步检验开启态；
2. 锁定 `accesskit = "=0.25.0"` + `accesskit_winit = "=0.34.0"`，严守 workspace `rust-version = "1.85"`；
3. 将 `crates/protocol/tests/semantic_and_schema_contracts.rs` 中 `Video` 无障碍角色断言升级为 `Role::Video`；
4. 输入框 `SetValue` 仅更新草稿并续期 **EditLease**，由显式 `Click` 或 `Enter` 触发提交。
