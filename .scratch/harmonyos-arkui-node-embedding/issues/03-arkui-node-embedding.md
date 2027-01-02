# 03: 鸿蒙主嵌入改为 ArkUI NodeContent/ContentSlot 节点挂载

**What to build:** 鸿蒙主嵌入路径从纯 Surface 升级为 ArkUI 节点挂载：经 C-API 把 Ironside 自绘节点直接挂入 ArkUI 节点树，让焦点、裁剪、输入法与无障碍语义由 ArkUI 承接；原来的 XComponent + OHNativeWindow 通道保留为纹理/媒体与兼容回退，不再是新能力的主集成面。

**Blocked by:** 02（鸿蒙 ArkTS 宿主按职责拆分）

**Status:** done

**Completion:** implemented（模拟器 API 24 端到端验证；物理机 API 26 与读屏签收随 Ticket 06）

关联 ADR-0048 决策 1（实现修订版）。节点路径以 `NodeContent` + `ContentSlot` 挂载 ArkUI 原生 XComponent 节点（`OH_ArkUI_SurfaceHolder`，要求 API 19+；API 12–18 自动回退声明式 XComponent 兼容通道），Surface 经 `OHNativeWindow` 交给 GPU 渲染；ArkUI 节点承接布局/裁剪/焦点属性，输入法与读屏语义仍由宿主 IME/A11y 桥接。保持零 Web 运行时与零 ArkWeb 约束。

- [x] 鸿蒙宿主通过 ArkUI C-API `NodeContent` + `ContentSlot` 将 Ironside 宿主渲染节点挂入 ArkUI 节点树，最小场景在 HarmonyOS 设备可见且可触摸（本次为 API 24 模拟器；物理 API 26 设备离线，见 Ticket 06）。
- [x] 节点路径下焦点属性（`clip=1;focusable=1;focus_on_touch=1`）、ArkUI `TextInput` 输入法与裁剪属性由 ArkUI 承接并实测（软键盘/拼音预编辑/候选上屏/取消组词无残留；`focus_events` 计数未单独断言）；XComponent Surface 通道保留为纹理/媒体与兼容回退。
- [x] 目标平台裁剪审计通过，零 ArkWeb / DOM / WebView 依赖。

## 验证记录

- `attachArkUiNode` 返回 `0`；`arkUiNodeStatus` 实测 `node=1;holder=1;callback=1;added=1;surface_active=1;attach_rc=0;created=1;changed=1;layout=1320x2856;clip=1;focusable=1;focus_on_touch=1;errors=0`。
- 真机/模拟器渲染：节点路径 Daypulse 全屏渲染（`evidence/node-path-daypulse.jpeg`），与 XComponent `embedMode:'surface'` 回退路径截图一致；`uitest` 点击 `+` 打开 `New session` 表单（`evidence/node-path-touch-new-session.jpeg`）。
- 输入法：点击原生 `TextInput` 唤起系统软键盘并显示光标/选区（New session 表单），拼音 `yue` 预编辑、候选词上屏“月”、取消组词后文本保持“月”（`evidence/pinyin-preedit.jpeg`）。
- 实现按官方 NDK 契约在 `NODE_CONTENT_EVENT_ON_ATTACH_TO_WINDOW` 插入容器节点，Surface 尺寸同步与 attach/resize barrier 放到 JS VSync 回合执行，规避 ArkUI 布局回调栈上同步屏障崩溃。
- 回退通道：`embedMode: 'surface'` 下 XComponent 渲染/触摸/输入法正常。
