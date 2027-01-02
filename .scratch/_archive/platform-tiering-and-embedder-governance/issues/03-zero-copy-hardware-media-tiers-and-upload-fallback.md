# 03: 零拷贝硬件媒体实证分级与显式上传回退契约

**What to build:** 让跨平台媒体开发者从公开接口状态与文档中清晰区分已验证零拷贝的 Apple Metal 路径与其他平台的显式上传回退路径，彻底清除将返回空值的占位函数标为已落地的误导性宣称。

**Blocked by:** None (can start immediately)

**Status:** done

关联规格用户故事 15、16、17、30，遵循 ADR-0031、ADR-0051、ADR-0052 与 ADR-0053。

- [x] 在 **GPU Renderer** 的外部硬件纹理导入契约中，以显式状态结果清晰区分 Apple 平台（macOS / iOS Metal `IOSurface`）的已验证零拷贝路径与 Linux、Windows、Android、HarmonyOS 的显式上传回退状态。
- [x] 同步更新能力矩阵、接口文档与注释，删除将硬编码返回空值的非 Apple 占位函数描述为零拷贝 HAL 已落地的表述，并明确新平台晋升零拷贝必须具备真实原生句柄导入、目标平台像素回读与单次精确释放证据。
- [x] Apple 平台自动化测试继续验证单平面与双平面 `IOSurface` 零拷贝导入、GPU 采样像素回读命中及释放计数精确为 1；非 Apple 平台与回退路径的自动化测试明确断言返回显式上传回退状态，禁止静默返回空值。
- [x] 核对扩展混合管线预热入口的文档与行为口径，明确宿主默认启动路径按 ADR-0051 实测冷启动与首用卡顿数据决定是否启用预热。

## Comments

- 2026-12-30 已完成实施与复验：公开 API 以 `ExternalTextureZeroCopyTier` / `ExternalTextureImportMode` 区分 Apple `IOSurface` 零拷贝与四端显式上传回退，通过 macOS Metal `IOSurface` 像素回读/单次释放测试与 Linux/Windows/Android/HarmonyOS 回退测试。
