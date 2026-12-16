# 01: 核实 spec 中标「待核实」的缺口

**What to build:** 逐条读代码核实 `spec.md` 中标「待核实」的缺口（3 悬停分发、8 无 Kernel 跨线程唤醒、9 主题、10 CJK/Emoji、11 图标、14 移动端），顺带抽查其余缺口的证据位置，把结论追加到 `spec.md` 的 `## Comments`。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 缺口 3：确认是否存在宿主悬停分发与 `StateStyle` 消费方
- [x] 缺口 8：确认不使用 Kernel 时能否从其他线程唤醒重绘
- [x] 缺口 9：确认主题系统是否在别处实现
- [x] 缺口 10：确认中英混排、Emoji 的测量与绘制是否一致
- [x] 缺口 11：确认 `VectorGraphic` / SVG 导入支持的子集（受硬性约束，不读取 ADM 图标，改为对照通用图标集子集）
- [x] 缺口 14：确认触摸手势、惯性滚动、软键盘、安全区域
- [x] 结论写入 `spec.md` 的 `## Comments`

## Comments

- 结论见 `spec.md` 末尾 2026-12-16 的核实记录。全部「待核实」项均成立（缺口 10 部分成立，范围已收窄），没有需要删除的缺口；另有新发现缺口 A–D。
- 2026-12-16：用户允许读取 ADM 图标后，补做了按实际图标的核对（63 个图标，Strict 0 通过），结论见 `spec.md`。
