# 09: 运行时 Sans-I/O 时钟与双击判定

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 4 节为运行时增加由宿主驱动的时钟：宿主传入当前时间，运行时输出 `next_deadline`，并基于它实现 `click_count`。

**Blocked by:** 06

**Status:** done

- [x] 运行时 API：推进时间、查询 `next_deadline`，运行时内部不起线程、不读系统时间
- [x] 组件可注册到期回调（供后续 Tooltip、光标闪烁、动画使用）
- [x] 按时间和距离阈值计算 `click_count`
- [x] 离线测试：手动推进时钟，断言双击判定与到期回调
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/engine/src/runtime/clock.rs`：`RuntimeClock`、`TimerId`、`DoubleClickConfig`，提供单调时间推进（`advance_time`）、最早到期查询（`next_deadline`）、定时器调度与取消（`schedule_timer`/`schedule_timer_at`/`cancel_timer`）及按时间与逻辑像素距离阈值计算的多击计数（`record_click`）。
- `Runtime::dispatch_pointer` 在 `Down` 事件时自动结合时钟计算 `click_count`，`unmount` 时清理挂起定时器与点击历史。
- 新增离线测试 `crates/engine/tests/runtime_clock_and_double_click.rs`（含双击/三击与超时/超距/换键重置及定时器顺序/取消）。
