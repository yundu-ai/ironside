# 12: 六端动态字号（`0.8×–2.0×`）、高对比度偏好响应与轻量/ICU4X 本地化格式

**What to build:** 打通六大原生平台的系统无障碍与视觉偏好实时注入，使用户在系统设置中调大字号至 `200%`、开启高对比度/`forced-colors` 或减弱透明度时，界面字号、控件高度、焦点边框与毛玻璃底色全局自适应且零文字截断；同时建立零重依赖的全球本地化格式化协议及可选按语种裁剪的纯 Rust ICU4X 扩展，支持按地区准确格式化数字、货币、百分比、日期与相对时间。

**Blocked by:** 03: 自适应高刷物理动画引擎与减弱动效降级, 11: 逻辑方向 `start`/`end` 布局原语与全链路 RTL 自动镜像

**Status:** resolved

- [x] 六端宿主通过零子进程原生 API 实时注入统一无障碍偏好：支持 `0.8×–2.0×` 动态字号缩放（允许控件声明上限）、高对比度与系统强制配色主题变体（保证 `>= 2 lp` 清晰焦点外框）、减弱透明度（毛玻璃自动降级为高对比实色底）与读屏器激活状态信号
- [x] 标准控件迁移为弹性最小高度与自适应内边距布局，验证 `2.0×` 动态字号下按钮、表单、导航、弹窗与列表项零文字截断与重叠
- [x] 核心国际化层定义零外部重依赖的本地化格式化协议（十进制数、货币、百分比、日期/时间、相对时间与列表拼接）与轻量默认回退实现
- [x] 提供可选按应用语种集合裁剪的纯 Rust ICU4X 格式化扩展，确认默认基础核心依赖树零 ICU 全量数据膨胀
- [x] 自动化测试覆盖 `2.0×` 大字无溢出、高对比度/减弱透明降级与多地区格式化结果断言，通过全工作区测试与跨平台 Clippy 零警告

## Verification

- 2026-12-27: `cargo test -p ironside-engine --test dynamic_type_and_a11y_prefs --locked`（2/2）、`cargo test -p ironside-widget --test dynamic_type_and_contrast --locked`（2/2）与 `cargo test -p ironside-core --features icu4x --locked`（75+4）全绿；`cargo tree -p ironside-core --edges normal --locked` 实证默认核心构建零 `icu_*` / `fixed_decimal` 依赖膨胀。
