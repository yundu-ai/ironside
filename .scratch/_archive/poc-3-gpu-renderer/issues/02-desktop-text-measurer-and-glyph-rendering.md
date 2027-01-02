# 02: 桌面字体测量器与 GPU 文字离屏绘制

**What to build:** 接入 `cosmic-text` 文本排版与字形图集渲染管线，为 **Layout Engine** 提供基于真实字体度量的桌面 **TextMeasurer**，使中英文文字（含字号、前景色与按最大宽度自动折行）能在无头 GPU 离屏画布中清晰渲染并通过像素回归验证。

**Blocked by:** `01: 图形栈升级与无头 GPU 矩形/边框/圆角/裁剪离屏闭环`、POC-2 `02: 接入 Taffy 实现 Flex / Stack 布局、ComputedGeometry 与 TextMeasurer`

**Status:** done

- [x] 接入 `cosmic-text` 实现桌面端 **TextMeasurer**（支持单行测量与按最大宽度自动折行），优先使用系统字体并支持注册轻量开源兜底字体以保障无头 CI 稳定
- [x] **GPU Renderer** 维护动态字形图集纹理并消费 **RenderScene** 中的文本绘制指令（支持逻辑坐标、字号、前景色与当前裁剪区约束）
- [x] 串联 **Runtime** → **Layout Tree**（桌面 **TextMeasurer**）→ **SceneBuilder** → **GPU Renderer** 离屏渲染，验证文本排版测量尺寸与实际绘制区域一致
- [x] 无头离屏集成测试覆盖：英文与中文/兜底字体渲染非空像素断言、前景色断言、宽容器单行与窄容器自动折行后高度与像素分布断言、裁剪区裁切超长文字断言

## Comments

- 已接入 `cosmic-text 0.13.2` 与动态 `R8Unorm` 1024×1024 字形图集，并保留无系统字体容器的内置位图回退；Metal 离屏中英文与裁剪像素测试全绿，0 警告。
