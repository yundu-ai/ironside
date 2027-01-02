# ironside-reactivity

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的零依赖响应式状态原语（`Signal`、`ReadSignal`、`WriteSignal`、`Observer` 与 `Subscription`）。

`ironside-reactivity` 位于 Ironside 工作区架构的**第 1 层**，默认零依赖（零外部运行期依赖、零内部 crate 依赖；仅在显式启用可选 `debug` feature 时引入 `ironside-debug` 以输出零残留信号调试探针），既可服务于 Ironside UI Runtime，也可作为独立的 Rust 响应式内核分发使用。

## 核心能力

- **细粒度响应式信号**：通过 `Signal::new` 或 `signal` 创建可变信号，并通过 `split_signal` 拆分为只读/只写句柄。
- **自动依赖追踪**：`with_observer` 自动收集闭包内的信号读取，对同一信号的重复读取去重，并严格隔离嵌套观察者作用域。
- **RAII 订阅生命周期**：通过 `Subscription::unsubscribe()` 显式退订或在 `Drop` 时自动取消通知，且不会延长已释放信号的生命周期。
- **可重入与 Panic 安全通知**：订阅回调中可安全地读取、修改、继续订阅或取消其他订阅；`with_observer` 内部发生 panic 时自动恢复观察者栈并清理部分创建的订阅。
- **无 `'static` 值约束**：支持借用数据与非 `'static` 类型，同样支持拥有所有权的类型。

## 公开 API

| 符号                          | 职责                                                            |
| ----------------------------- | --------------------------------------------------------------- |
| `Signal<T>` / `signal(value)` | 拥有所有权的读写响应式信号                                      |
| `ReadSignal<T>`               | 只读信号句柄（可读取与订阅）                                    |
| `WriteSignal<T>`              | 只写信号句柄                                                    |
| `split_signal(sig)`           | 将 `Signal<T>` 拆分为 `(ReadSignal<T>, WriteSignal<T>)`         |
| `with_observer(on_notify, f)` | 在追踪信号读取的上下文中执行 `f`，返回 `(result, Subscription)` |
| `Subscription`                | RAII 订阅守卫，在 `unsubscribe()` 或 `Drop` 时退订              |

## 使用示例

```rust
use std::cell::Cell;
use std::rc::Rc;

use ironside_reactivity::{signal, split_signal, with_observer};

let count = signal(1);
let (read_count, write_count) = split_signal(count);

let notifications = Rc::new(Cell::new(0));
let hits = Rc::clone(&notifications);

let (doubled, sub) = with_observer(
    move || hits.set(hits.get() + 1),
    || read_count.get() * 2,
);
assert_eq!(doubled, 2);

write_count.set(5);
assert_eq!(read_count.get(), 5);
assert_eq!(notifications.get(), 1);

sub.unsubscribe();
write_count.set(6);
assert_eq!(notifications.get(), 1);
```

## 测试与基准

```bash
# 运行单元测试与属性测试
cargo test -p ironside-reactivity --locked

# 运行热点路径基准测试
cargo bench -p ironside-reactivity --bench reactivity_hotpaths
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
