# ADR-006: Theme 运行时切换与 Dark Mode 自动切换

## 状态

已批准 - 2026-09-22

## 背景

Ironside 需要支持运行时主题切换和系统 Dark Mode 自动适配。

## 决策

### 1. Theme 系统架构

```
Theme (Design Tokens)
    |
    +-- Color Palette (primary, secondary, background, surface, etc.)
    +-- Typography (font family, size, weight)
    +-- Spacing (scale, unit)
    +-- Shape (corner radius, border)
    +-- Elevation (shadow, opacity)
    +-- Animation (duration, curve)
```

### 2. 运行时切换

```rust
// 主题定义为数据结构，可序列化
struct Theme {
    id: ThemeId,
    name: String,
    tokens: DesignTokens,
    mode: ThemeMode,
}

// Runtime 提供主题切换 API
impl Runtime {
    pub fn set_theme(&mut self, theme: Theme);
    pub fn get_current_theme(&self) -> &Theme;
    pub fn list_themes(&self) -> Vec<Theme>;
}
```

### 3. Dark Mode 自动切换

**策略：平台感知 + 用户偏好**

```rust
enum ThemeMode {
    Light,
    Dark,
    System,      // 根据平台自动切换
    Custom,      // 用户自定义
}
```

**平台检测：**

- Windows: 注册表/系统设置
- macOS: NSAppearance
- Linux: GTK 设置/环境变量
- Android: AppCompat 夜间模式
- iOS: UIUserInterfaceStyle
- HarmonyOS: 系统主题设置

### 4. 切换触发点

| 场景                | 触发方式               |
| ------------------- | ---------------------- |
| 应用内切换          | `Runtime::set_theme()` |
| 系统 Dark Mode 变化 | 平台事件监听           |
| 应用启动            | 读取保存的偏好         |
| 用户手动选择        | 应用设置界面           |

### 5. 切换影响范围

```
Theme Change
    |
    +-- Re-compute Styles (all widgets)
    +-- Re-layout (if spacing/size changes)
    +-- Re-render (GPU/Native/Terminal)
    +-- Update Accessibility Contrast
```

### 6. 性能优化

- 主题变更批处理
- 缓存计算样式
- 部分重绘（只更新颜色相关）

### 7. 主题来源

| 来源           | 优先级 | 可覆盖         |
| -------------- | ------ | -------------- |
| 应用默认主题   | 1      | 用户偏好       |
| 用户保存主题   | 2      | 系统 Dark Mode |
| 系统 Dark Mode | 3      | 应用指定       |
| 主题插件       | 4      | 运行时指定     |

## 实施计划

1. `ironside-theme` - Theme/DesignTokens 数据结构
2. 主题切换 Runtime API
3. 平台 Dark Mode 检测
4. 样式重新计算
5. 渲染器颜色更新

## 参考

- Ironside Architecture v0.3.0 第 5.5 章
- Material Design Theming
- Apple Human Interface Guidelines
