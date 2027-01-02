# 01: `RenderScene` 不可变快照、单槽合并邮箱独立渲染线程与后台同步屏障（ADR-0029）

**What to build:** 将 UI 主线程的响应式计算、布局与场景生成同图形命令编码及呈现彻底解耦：通过不可变 `Arc<RenderScene>` 快照与单槽最新帧合并邮箱（Conflating Mailbox）将绘制交付至专用渲染提交线程，使高负载业务重算不再阻塞 120Hz 手势与提交节奏，同时为窗口缩放、移动切后台与无头像素测试提供安全确定性的同步屏障与同步直连模式。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] **RenderScene** 支持以不可变 `Arc<RenderScene>` 快照连同尺寸、缩放因子与增量纹理/字体版本向独立渲染提交线程单向交付，线程间零共享可变 **Widget Tree** 或 **Signal**
- [x] 单槽最新帧合并邮箱在渲染线程繁忙或等待 VSync 时自动覆盖过期中间帧并统计丢弃计数，彻底杜绝帧队列积压造成的输入延迟
- [x] 窗口 Resize、桌面关闭与移动端切后台（释放 GPU **Surface** 与 **EditLease**）通过显式同步屏障等待在途 GPU 命令安全结束后再返回宿主，杜绝后台提交竞态崩溃
- [x] 无头像素渲染测试与只读截帧诊断继续保留确定性单线程同步模式，原有 **GPU Renderer** 集成测试零回归
- [x] 通过高并发高频提交丢帧断言、后台同步屏障与多端（macOS / Linux / Windows / iOS）交叉 `clippy` 门禁，所有源文件 ≤ 500 行
