# 08: 打通 `AppController` 与 C-FFI 双向 `IME` 几何及文本上下文同步协议

**What to build:** 让移动端与 HarmonyOS 上的中文及多语言输入法真正具备原生级光标锚定、候选词联想与选区编辑体验：在运行时、**AppController** 与 C-FFI 层暴露聚焦文本控件的只读 **IME** 快照（精确的光标视口矩形、选区矩形列表以及光标前后上下文文本与选中文本），并在 iOS、Android、HarmonyOS 三端原生壳中全面接线，彻底淘汰固定占位坐标与空文本上下文。

**Blocked by:** 05 (`05-mobile-harmonyos-abi-single-source-and-compiler-gates`)

**Status:** resolved

- [x] 运行时与 **AppController** 新增只读 **IME** 状态快照导出，精确计算聚焦文本控件的光标逻辑矩形与选区矩形列表（完整叠加容器滚动偏移、四向安全区与软键盘避让 `viewport_offset`），并支持按请求长度读取光标前后文本切片与当前选中文本
- [x] C-FFI 桥接层、C 头文件、Android JNI 与 HarmonyOS N-API 同步暴露对应只读查询符号并保持内存释放契约清晰、无泄漏
- [x] iOS 原生壳将 `UITextInput` 的 `caretRect`、`firstRect`、`selectionRects` 与位置查询全部接入真实 FFI 查询数据，彻底移除 `(0, 0, 2, 20)` 硬编码占位并全面采用窗口场景屏幕缩放因子
- [x] Android 原生壳的 `InputConnection` 完整实现 `getTextBeforeCursor`、`getTextAfterCursor`、`getSelectedText` 与 `getExtractedText`，HarmonyOS 原生壳接入 `@kit.IMEKit` 光标矩形上报与 `XComponent` 重建恢复契约
- [x] 通过无头 **AppController** 双向 **IME** 坐标与上下文离线集成测试及跨语言 ABI 编译器校验，满足单文件 ≤ 500 行与全平台 `clippy` 门禁
