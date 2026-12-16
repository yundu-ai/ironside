# ADR-002: 异步响应式基础设施

## 状态

已批准 - 2026-09-22

## 背景

`ironside-reactivity` 是独立的 Rust 响应式基础设施，需要定义其能力边界和异步支持策略。

## 决策

### 1. 独立性要求

`ironside-reactivity` 必须：

- 不依赖 `ironside-ui`
- 不依赖 Renderer 或 Platform
- 不要求使用 Ironside Component Tree
- 不要求使用 Ironside Runtime
- 拥有独立测试、文档和发布流程

### 2. 核心 API 候选（P0）

- `Signal<T>` - 可读写信号
- `ReadSignal<T>` - 只读信号
- `WriteSignal<T>` - 写信号
- `signal()` - 创建信号的工厂函数
- `split_signal()` - 分离读写

### 3. 异步支持策略

**原则：不强制 Send + Sync**

| API              | Send   | Sync   | 说明            |
| ---------------- | ------ | ------ | --------------- |
| Signal (default) | 根据 T | 根据 T | 局部线程信号    |
| Signal::async    | Yes    | Yes    | 线程安全信号    |
| Memo             | 根据 T | 根据 T | 计算值          |
| Effect           | No     | No     | 副作用，UI 线程 |
| Watch            | 根据 T | No     | 监听变化        |

### 4. Runtime 集成方式

通过独立 Adapter 连接 Ironside Runtime：

```
ironside-reactivity
     ^
     |
  Adapter
     |
     v
ironside-runtime
     |
     v
 ironside-ui
```

### 5. 批处理与调度

- 更新自动批处理
- Effect 异步调度
- 明确的清理语义
- Panic 安全

## 选项考虑

| 选项             | 优点            | 缺点               | 选择理由                |
| ---------------- | --------------- | ------------------ | ----------------------- |
| 完全同步         | 简单            | 无法处理异步数据源 | 不满足现代 UI 需求      |
| 强制 Send + Sync | 线程安全        | 性能开销大         | 本地线程信号更高效      |
| 内置异步运行时   | 方便            | 依赖复杂           | 通过 Adapter 模式更灵活 |
| Proxy-based      | JavaScript 兼容 | Rust 生态不常见    | Rust 特化实现更好       |

## 实施计划

1. 实现核心 Signal/ReadSignal/WriteSignal
2. 实现 Memo/Computed
3. 实现 Effect
4. 创建 Runtime Adapter
5. 独立测试和文档

## 参考

- Ironside Architecture v0.3.0 第 4 章
- Dioxus reactive system
  -leptos reactive
