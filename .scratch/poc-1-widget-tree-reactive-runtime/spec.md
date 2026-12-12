# POC-1：Widget Tree + Reactive Runtime

**Status:** ready-for-agent
**Labels:** poc, priority:p0
**来源:** ADR-008（POC 验证计划）POC-1；遵守 ADR-002（异步响应式基础设施）

## Problem Statement

Ironside 的 Layout Tree、RenderScene、各类 Renderer 和 Platform Host 都要从 Widget Tree 推导，而 Widget Tree 由 Signal 驱动更新。目前这一层只是骨架：

- Component trait 是 `view/update/Message` 风格的占位，和 Signal 驱动的模型没有接上；
- Runtime 只能塞进一棵现成的 Widget Tree，`update()` 是空实现；
- Signal 读取不会记录依赖，WriteSignal 写入不会通知订阅者；
- Event 类型已定义，但没有任何分发路径。

在这一层没被证明可行之前，POC-2（Layout）、POC-3（GPU Renderer）都缺少可信的输入。框架贡献者需要一个能跑通"Component 声明 → Runtime 实例化为 Widget → Signal 变化 → 只重建受影响的 Widget → Event 回流到 Component"闭环的最小实现，以及能在无窗口、无渲染的环境下验证它的测试。

## Solution

交付一个纯数据层的最小 Runtime：

- 开发者实现 Component，在构建时通过上下文读取 Signal、声明子 Component、注册 Event 处理器，返回一个 WidgetNode 描述；
- Runtime 挂载根 Component，将其及所有子 Component 实例化为 Widget，组成 Widget Tree；
- 构建期间读取的 Signal 被自动记录为该 Widget 的依赖；Signal 变化后，Runtime 在下一次刷新时只重建依赖它的 Widget，其余子树保持不变，Widget 身份（WidgetId）跨重建稳定；
- 外部（测试，将来是 Platform Host）向指定 WidgetId 投递 Event，Event 从目标 Widget 向祖先冒泡，处理器可写 Signal 从而触发重建；
- Widget 挂载、卸载时调用 Component 的生命周期钩子；
- 外部可以读取 Widget Tree 快照，并订阅"哪些 Widget 发生了变化"的通知，供将来的 Layout/Renderer 消费。

不涉及布局、渲染、平台窗口。

## User Stories

1. 作为框架贡献者，我希望用一个 trait 定义 Component，并在构建方法里返回 WidgetNode，以便用统一方式描述 UI 语义。
2. 作为框架使用者，我希望 Component 能携带自己的属性（普通 Rust 字段），以便同一 Component 类型可以配置出不同的 Widget。
3. 作为框架使用者，我希望在一个 Component 的构建结果里嵌入其他 Component，以便由小单元组合出复杂 UI。
4. 作为框架使用者，我希望嵌套任意层级的 Component，以便表达真实应用的层级结构。
5. 作为框架使用者，我希望 Runtime 挂载根 Component 后给出完整的 Widget Tree，以便确认 UI 结构正确。
6. 作为框架使用者，我希望每个 Widget 有唯一的 WidgetId，以便定位、投递 Event 和调试。
7. 作为框架使用者，我希望在构建期间读取 Signal 时自动登记依赖、无需手写依赖列表，以便不遗漏也不冗余。
8. 作为框架使用者，我希望 Signal 变化后对应的 Widget 被重建，以便 UI 与应用状态保持一致。
9. 作为框架使用者，我希望未依赖该 Signal 的 Widget 不被重建，以便更新开销与变化范围成正比。
10. 作为框架使用者，我希望一次刷新内多次 Signal 写入只导致每个受影响 Widget 重建一次，以便批量更新不浪费。
11. 作为框架使用者，我希望重建时依赖集合被重新计算（条件分支不再读取的 Signal 不再触发重建），以便依赖始终准确。
12. 作为框架使用者，我希望通过 WriteSignal 写入与通过 Signal 写入有相同的通知效果，以便读写分离不会悄悄丢失更新。
13. 作为框架使用者，我希望父 Widget 重建时，位置与类型未变的子 Widget 保留原 WidgetId，以便将来的 Layout/Renderer 能做增量处理。
14. 作为框架使用者，我希望为同级子节点指定 key，使重排后的子 Widget 仍保留原身份，以便列表重排不导致整体重建。
15. 作为框架使用者，我希望在构建时为当前 Widget 注册 Event 处理器，以便响应指针、键盘、焦点事件。
16. 作为框架使用者，我希望投递到某 WidgetId 的 Event 从目标沿祖先链冒泡，以便父 Component 能统一处理子节点的交互。
17. 作为框架使用者，我希望处理器可以停止冒泡，以便内层 Component 能独占某个 Event。
18. 作为框架使用者，我希望父 Component 能把回调（或 WriteSignal）作为属性传给子 Component，以便子 Component 通知父 Component。
19. 作为框架使用者，我希望 Event 处理器写入 Signal 后，下一次刷新反映在 Widget Tree 上，以便完成"交互 → 状态 → UI"闭环。
20. 作为框架使用者，我希望 Widget 首次进入 Widget Tree 时触发挂载钩子，以便初始化资源。
21. 作为框架使用者，我希望 Widget 离开 Widget Tree 时（包括随父 Widget 一起移除）触发卸载钩子，并释放其依赖登记，以便清理资源且不再收到无效重建。
22. 作为框架使用者，我希望在同一进程里创建多个互不干扰的 Runtime，以便隔离测试或运行多个 UI 实例。
23. 作为框架使用者，我希望读取 Widget Tree 快照并按 WidgetId 查询节点，以便测试和调试时检查当前状态。
24. 作为未来的 Layout/Renderer 实现者，我希望订阅每次刷新后发生变化的 WidgetId 集合，以便只处理变化部分。
25. 作为框架使用者，我希望向不存在的 WidgetId 投递 Event 时得到明确错误而不是 panic，以便调试误用。
26. 作为框架贡献者，我希望所有 Component 都满足同一 trait 并能以 trait 对象存放在 Runtime 中，以便 Runtime 统一调度。
27. 作为注重性能的贡献者，我希望对 100 个 Widget 的挂载、单 Signal 更新、单次 Event 分发建立基准，以便后续 POC 有对比基线。
28. 作为框架贡献者，我希望 ironside-reactivity 仍不依赖 Runtime 或 Component，以便遵守 ADR-002 的独立性要求。

## Implementation Decisions

**Component trait 重定义**
- 用"构建方法 + 可选生命周期钩子"取代现有 `Properties / Message / view / update` 占位设计。属性就是实现类型自身的字段；状态放在 Signal 里，而不是 Message 驱动的 update。
- 构建方法接收一个构建上下文的可变引用，返回 WidgetNode。生命周期钩子为挂载与卸载，默认空实现。
- 去掉 `Send + Sync` 约束：Glossary 规定 Signal 为 `!Send`、仅限 UI 线程，持有 Signal 的 Component 不可能是 `Send`。Runtime 按单线程设计。
- 现有 VoidComponent 随新 trait 调整。

**构建上下文**
- 由 Runtime 在每次构建某个 Widget 时创建，向 Component 提供：当前 WidgetId、注册 Event 处理器、声明子 Component。
- 依赖登记不经过上下文的显式 API，而是在构建期间读取 Signal 时自动发生（见下）。

**WidgetNode**
- 保留现有 `Empty / Text / Container / Placeholder`，新增一个"子 Component"变体，承载一个待 Runtime 实例化的 Component（trait 对象）及可选 key。
- 不新增 Column/Row/Fragment/Conditional：方向属于布局（POC-2），条件渲染用 `Empty` 即可表达。
- WidgetId 由 Runtime 分配（复用 ironside-types 的 IdGenerator），Component 构建时不需要自己造 Id。

**Widget Tree 与 Runtime**
- Runtime 是 Widget Tree 的唯一所有者，内部持有：每个 Widget 的 Component、父子关系、Event 处理器、依赖集合、脏标记。
- 公开能力：创建、挂载根 Component、刷新（处理所有脏 Widget）、读取 Widget Tree 快照、按 WidgetId 查询、投递 Event、订阅变化通知、卸载。
- 刷新是显式的：Signal 写入只把依赖它的 Widget 标脏，真正重建发生在 Runtime 刷新时。这同时实现了 ADR-002 要求的自动批处理，并让测试确定性地控制时机。
- 重建一个 Widget 时，与旧子节点按（key，否则位置）+ 类型对齐：匹配者保留 WidgetId 并递归对比，不匹配者卸载旧的、挂载新的。这是最小化的身份保持，不是完整的 diff 优化。
- 重建前清空该 Widget 的旧依赖与 Event 处理器，以构建时重新登记的为准。

**Signal 依赖跟踪（ironside-reactivity 改动）**
- 在 ironside-reactivity 内增加通用的"当前观察者"跟踪机制：在某观察者作用域内读取 Signal 时，将该 Signal 登记给观察者。此机制不认识 Widget 或 Runtime，保持 ADR-002 的独立性。
- Runtime 侧的 Adapter 在构建每个 Widget 时进入观察者作用域，把登记结果映射为"Widget → Signal"依赖，Signal 变化时将对应 Widget 标脏。
- 修复 WriteSignal 写入不通知订阅者的问题；通知应在释放内部借用后进行，避免订阅者回读时重复借用 panic。
- 订阅需可取消（Widget 卸载或依赖重算时），避免泄漏和对已移除 Widget 的标脏。

**Event 分发**
- 沿用现有 Event / PointerEvent / KeyboardEvent / FocusEvent / WindowEvent 类型。WindowEvent 不针对某个 Widget，POC-1 只对前三类做冒泡分发。
- 投递目标是 WidgetId；从目标沿父链向上依次调用已注册处理器，处理器可停止冒泡。目标不存在时返回 ironside-types 的 Error。
- 处理器在 Runtime 外部借用之外执行，可自由写 Signal；写入的效果在下一次刷新生效。

**变化通知**
- 每次刷新结束后，向订阅者报告本次新增、移除、重建的 WidgetId 集合。没有变化时不通知。

## Testing Decisions

**好测试的标准**
- 只通过公开 API 观察外部行为：挂载后 Widget Tree 的形状与内容、刷新后哪些 Widget 变了/没变、Event 投递后 Signal 与 Widget Tree 的结果、生命周期钩子是否被调用。
- 不断言内部数据结构（依赖表、脏集合的内容）。"未依赖的 Widget 没被重建"通过 WidgetId 不变 + 构建次数计数器（测试 Component 自带）来观察。
- 使用真实的测试 Component，不 mock Runtime 或 Signal；每个测试新建自己的 Runtime，彼此独立且确定。

**测试 seam（已与用户确认：只开一个）**
- 唯一 seam：ironside-runtime 的公开 Runtime API。流程为"挂载根 Component → 读 Widget Tree 快照 → 写 Signal → 刷新 → 观察变化 → 投递 Event → 再观察"。测试放在该 crate 的集成测试中。
- Component trait、WidgetNode、构建上下文、Reactivity↔Runtime Adapter 都通过这个 seam 间接覆盖，不单独开测试入口。
- ironside-reactivity 保留其已有的单元测试 seam，补充观察者跟踪与 WriteSignal 通知的测试；这是该 crate 自身的公开 API，不算新增 seam。

**覆盖的场景**
- 单个、嵌套、多层 Component 的挂载结果；
- Signal 更新只重建依赖它的 Widget；多次写入合并为一次重建；条件分支导致依赖变化；
- 父重建时子 Widget 的身份保持，带 key 的重排；
- Event 冒泡、停止冒泡、回调/WriteSignal 从子传父、无效目标报错；
- 挂载/卸载钩子，含随父节点级联卸载，卸载后 Signal 写入不再触发任何工作；
- 多个 Runtime 共用同一 Signal 类型但互不干扰；
- 变化通知的内容。

**基准**
- 100 个 Widget 的挂载、单 Signal 更新后的刷新、单次 Event 分发三项建立基线（参考 ADR-008 的目标量级：挂载与更新 < 1ms，分发 < 0.1ms），记录结果，不作为 CI 硬门槛。

**先例**
- 仓库目前只有各 crate 内的 `#[cfg(test)]` 冒烟测试（如 ironside-reactivity 的 Signal 基本读写），尚无集成测试或基准先例，本 POC 将建立第一个。

## Out of Scope

- Layout Tree、Constraints、Computed Geometry（POC-2）。
- RenderScene 生成与任何 Renderer（POC-3 起）。
- Platform Host、窗口、真实输入设备；Event 由测试注入。
- 命中测试（坐标 → WidgetId）；POC-1 直接按 WidgetId 投递。
- Memo、Effect、Scope、`Signal::async` 等 ADR-002 中的其余响应式能力。
- 多线程 Runtime。
- 完整的 diff/协调优化；只做保持 WidgetId 所需的最小对齐。
- 无障碍树、样式与主题、文本度量、Plugin 与 Extension Point、热重载、持久化。

## Further Notes

- 本 spec 取代同目录旧版 spec 和 `.scratch/poc-1-widget-tree-reactive-runtime.md`。旧文档与 `issues/` 下 6 个子 ticket 仍使用 `ferrum-*` 旧命名，并包含本 spec 已放弃的设计（`Component: Send + Sync`、Column/Row/Fragment/Conditional 变体），拆票时需要按本 spec 重写。
- 主要风险：在构建期间自动登记依赖需要 ironside-reactivity 提供观察者上下文，而现有 Signal 基于 `Rc<RefCell<…>>` 并在持有可变借用时回调订阅者；重入借用是最可能出错的地方，应最先验证。
- 通过标准（对应 ADR-008 POC-1 验证项）：Component trait 定义可用；WidgetNode 能表达嵌套 Component 结构；Signal 更新只重建受影响的 Widget；Event 冒泡与回流闭环跑通；基准数据已记录。
