# 13: 移动端 Safe Area 根布局、`viewport_offset` 1:1 坐标不变量与通用 C-FFI 入口

**What to build:** 确立移动端与 HarmonyOS 的坐标与装配正确性：让 **AppController** 将四向 Safe Area Insets 作为根布局内边距生效（不再丢弃右边缘且不再仅做视觉平移），在软键盘避让或弹性过滚产生 `viewport_offset` 时于触摸 **Hit Test** 前执行精确逆变换，保证渲染像素与点击热区 1:1 对齐；同时补充面向第三方业务应用的通用 C-FFI 装配入口，不再局限于写死的演示 Todo 工厂。

**Blocked by:** 01 (`01-runtime-dirty-flags-and-event-loop`), 06 (`06-platform-winit-feature-decoupling`)

**Status:** resolved

- [x] **AppController** 将四向 Safe Area（`top`/`right`/`bottom`/`left`）注入根布局视口内边距，内容与控件在刘海屏/圆角屏四边均按真实几何排版
- [x] 存在 `viewport_offset`（软键盘避让、弹性过滚）时，触摸输入在进入 **Hit Test** 与事件分发前施加精确的对称逆平移，保证任意按钮的渲染矩形与可点热区完全重合
- [x] 新增通用的移动 C-FFI 应用工厂注册/创建入口（同步更新 `IronsideBridge.h` 声明与符号自检脚本），允许宿主壳接入自定义业务应用而不限于演示 Todo 应用
- [x] 修正 iOS 原生壳在每次 `touchesBegan` 盲目拉起软键盘的问题（改为按 `ironside_app_soft_keyboard_visible` 受控显隐）
- [x] 通过移动端无头坐标对齐集成测试、C11 头文件严格校验与 `check-mobile-env.sh --skip-cargo` 门禁，满足单文件 ≤ 500 行与 `clippy` 门禁
