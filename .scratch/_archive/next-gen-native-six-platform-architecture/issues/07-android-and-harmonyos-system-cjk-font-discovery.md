# 07: Android 与 HarmonyOS 系统 CJK 字体内存映射发现（零堆拷贝防豆腐块，ADR-0028）

**What to build:** 复用物理 iPhone 17 Pro 实机踩坑经验，为 Android 与 HarmonyOS 建立确定性、零数十 MB 堆内存拷贝的系统字体发现与 `zh-Hans` 简体中文回退链，使两端原生渲染在默认状态下即可完整显示中英文、标点符号与彩色 Emoji，彻底避免缺字豆腐块。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] **GPU Renderer** 针对 Android 目标实现系统字体目录探测与内存映射加载（优先加载系统 `Roboto`、`NotoSansCJK`、`NotoColorEmoji` 与回退字体，支持解析系统字体配置优先命中 `zh-Hans` 简体中文回退链）
- [x] **GPU Renderer** 针对 HarmonyOS 目标实现系统字体目录探测与内存映射加载（优先加载 `HarmonyOS_Sans_SC`、`HarmonyOS_Sans`、`NotoSansCJK` 与系统 Emoji 字体）
- [x] 字体扫描按确定性顺序排序、去重并跳过已加载的主字体，全链路采用文件内存映射避免将数十 MB CJK 字体集合全量读入堆内存
- [x] 在离线单元测试中覆盖模拟 Android / HarmonyOS 系统字体目录与系统字体配置解析、确定性排序去重及 `zh-Hans` 优先回退验证，并通过跨平台交叉 `clippy` 与单文件 ≤ 500 行门禁
