# 02: Signal 观察者跟踪与通知修复

**What to build:** ironside-reactivity 的使用者可以开启一个"观察者作用域"，在其中读取的所有 Signal 被自动登记给该观察者，之后这些 Signal 变化时观察者收到通知。同时修复现有问题：通过 WriteSignal 写入不会通知订阅者；Signal 在持有内部可变借用时回调订阅者，订阅者回读会重复借用 panic。该机制是通用的，不认识 Widget 或 Runtime（ADR-002 独立性要求）。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 在观察者作用域内读取 Signal（含 ReadSignal）会把该 Signal 登记给当前观察者；作用域外读取不登记
- [x] 作用域可嵌套，内层读取只登记给内层观察者
- [x] 登记过的 Signal 被写入后，观察者收到通知
- [x] 通过 Signal 与通过 WriteSignal 写入的通知效果一致
- [x] 通知在释放内部借用后进行；订阅者在回调中读取同一 Signal 不会 panic
- [x] 订阅可取消，取消后不再收到通知
- [x] ironside-reactivity 仍不依赖 Runtime、Component 或 Widget 相关 crate
- [x] 以上行为在 ironside-reactivity 自身的单元测试中覆盖

## Comments

- 已在提交 `30a0762` 完成，13 项单元测试通过且保持零依赖。
