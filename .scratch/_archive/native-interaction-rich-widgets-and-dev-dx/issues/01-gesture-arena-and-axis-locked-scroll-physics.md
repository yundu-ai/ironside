# 01: 确定性手势仲裁器与分轴滚动物理（Gesture Arena & Axis Locking）

**What to build:** 为引擎与移动端输入链路落地确定性 **Gesture Arena（手势仲裁器）** 与分平台滚动物理配置文件（`ScrollPhysicsProfile`），支持点击、双击、长按、纵向拖拽、横向拖拽、双指缩放与系统边缘侧滑返回让渡；实现同轴嵌套滚动的剩余位移向上移交、正交方向主导角锁定，并在输入分发与物理累加两处严格锁死非可滚动轴，彻底消除纵向页面被误横拖、滚动误触发按钮点击以及嵌套滚动冲突。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 确定性 **Gesture Arena** 支持 `Tap`、`DoubleTap`、`LongPress`、`VerticalDrag`、`HorizontalDrag`、`PinchScale` 与边缘安全带侧滑返回让渡，识别器获胜时自动广播取消其余竞争者并清除按压高亮态
- [x] 同轴嵌套滚动容器支持剩余位移向上移交给外层滚动容器或下拉刷新识别器；正交方向嵌套滚动按首段主导位移角锁定单一赢家
- [x] 分平台 `ScrollPhysicsProfile`（iOS 指数衰减 + 非线性橡皮筋弹簧回弹）按输入单调时间戳 `now_ms` 确定性演进，静止后及时上报无待处理 deadline 停止空转
- [x] 非可滚动轴（`Overflow::Clip` / `Overflow::Hidden`）严格锁死，斜向滑动不产生任何跨轴偏移或橡皮筋越界
- [x] 无头确定性输入回放测试覆盖全部手势竞争矩阵与滚动物理回归，并全量通过 `cargo test --workspace --locked` 与跨平台 Clippy 零警告
