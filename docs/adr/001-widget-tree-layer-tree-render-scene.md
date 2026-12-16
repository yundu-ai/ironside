# ADR-001: Widget Tree / Layer Tree / RenderScene 分层架构

## 状态

已批准 - 2026-09-22

## 背景

Ironside 需要定义 UI 渲染的完整数据流，从组件语义到最终 GPU/原生控件/终端输出。

## 决策

采用四层分离架构：

```
Application
    |
    v
Component / Widget Tree <---- Reactivity
    |
    +----> Event & Lifecycle Runtime
    |
    v
Layout Tree ----> Layout Engine ----> Computed Geometry
    |                                      |
    +--------------> Style / Theme --------+
                                           |
                                           v
                              Render Scene / Native Nodes
                                           |
                       +-------------------+-------------------+
                       |                   |                   |
                   GPU Renderer       Native Renderer     Terminal Renderer
                       |                   |                   |
                       +-------------------+-------------------+
                                           |
                                  Platform Host / Surface
```

### 层级职责

1. **Widget Tree** (组件语义层)
   - 开发者编写的可组合单元
   - 定义属性、状态和行为
   - Runtime 管理的组件实例与语义节点结构
   - 不直接发出 GPU 命令

2. **Layout Tree** (布局计算层)
   - 基于 Widget Tree 的布局节点
   - 接收 Constraints 进行测量
   - 输出 Computed Geometry (Position + Size)
   - 与具体 Renderer 解耦

3. **RenderScene** (与后端无关的视觉场景)
   - 描述绘制所需的几何、裁剪、变换、颜色等
   - 不包含 GPU API 对象或操作系统 View 对象
   - GPU Renderer、Native Renderer、Terminal Renderer 消费同一份数据

4. **Renderer 后端** (具体呈现)
   - GPU Renderer: wgpu 自绘
   - Native Renderer: 平台原生控件
   - Terminal Renderer: 终端 Cell

## 选项考虑

| 选项                    | 优点     | 缺点              | 选择理由               |
| ----------------------- | -------- | ----------------- | ---------------------- |
| 单一 Render Tree        | 简单     | 绑定具体 Renderer | 无法支持多后端         |
| 直接 Widget -> Renderer | 快速     | 违反分离原则      | 难以测试和维护         |
| 完全分离四层            | 严格分层 | 代码量大          | 符合 Ironside 架构原则 |

## 实施计划

1. 实现 `ironside-widget` - Widget Tree 结构
2. 实现 `ironside-layout` - Layout Tree 与测量
3. 实现 `ironside-scene` - RenderScene 数据结构
4. 实现各 Renderer - 消费 RenderScene

## 参考

- Ironside Architecture v0.3.0 第 5 章
