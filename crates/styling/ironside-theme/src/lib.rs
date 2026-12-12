//! Ironside 主题系统
//!
//! 主题定义与运行时主题切换。

use ironside_style::{Color, Style};

/// 主题
#[derive(Debug, Clone)]
pub struct Theme {
    pub name: String,
    pub light: ThemeStyle,
    pub dark: ThemeStyle,
}

impl Theme {
    /// 创建新主题
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            light: ThemeStyle::default(),
            dark: ThemeStyle::dark_default(),
        }
    }
}

/// 主题样式
#[derive(Debug, Clone, Default)]
pub struct ThemeStyle {
    pub background: Color,
    pub surface: Color,
    pub primary: Color,
    pub secondary: Color,
    pub error: Color,
    pub text: Color,
    pub text_secondary: Color,
}

impl ThemeStyle {
    /// 默认深色主题
    pub fn dark_default() -> Self {
        Self {
            background: Color::rgb(18, 18, 18),
            surface: Color::rgb(24, 24, 24),
            primary: Color::rgb(30, 144, 255),
            secondary: Color::rgb(65, 105, 225),
            error: Color::rgb(255, 99, 71),
            text: Color::rgb(240, 240, 240),
            text_secondary: Color::rgb(160, 160, 160),
        }
    }
}

/// 主题管理器
pub struct ThemeManager {
    current_theme: Theme,
}

impl ThemeManager {
    /// 创建新的主题管理器
    pub fn new() -> Self {
        Self {
            current_theme: Theme::new("default"),
        }
    }

    /// 获取当前主题
    pub fn current_theme(&self) -> &Theme {
        &self.current_theme
    }

    /// 设置主题
    pub fn set_theme(&mut self, theme: Theme) {
        self.current_theme = theme;
    }
}

impl Default for ThemeManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_creation() {
        let theme = Theme::new("test");
        assert_eq!(theme.name, "test");
    }

    #[test]
    fn test_theme_manager() {
        let manager = ThemeManager::new();
        assert_eq!(manager.current_theme().name, "default");
    }
}
