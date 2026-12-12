//! Ironside 样式系统
//!
//! Rust 类型化的样式定义，不依赖 CSS。

/// 样式属性
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    pub background_color: Option<Color>,
    pub color: Option<Color>,
    pub font_size: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub padding: Option<Insets>,
    pub margin: Option<Insets>,
    pub border: Option<Border>,
    pub corner_radius: Option<f32>,
    pub opacity: Option<f32>,
    pub transform: Option<Transform>,
}

impl Style {
    /// 创建空样式
    pub fn empty() -> Self {
        Self::default()
    }

    /// 合并样式（source 覆盖 self）
    pub fn merge(&self, source: &Self) -> Self {
        Self {
            background_color: source.background_color.or(self.background_color),
            color: source.color.or(self.color),
            font_size: source.font_size.or(self.font_size),
            font_weight: source.font_weight.or(self.font_weight),
            padding: source.padding.or(self.padding),
            margin: source.margin.or(self.margin),
            border: source.border.or(self.border),
            corner_radius: source.corner_radius.or(self.corner_radius),
            opacity: source.opacity.or(self.opacity),
            transform: source.transform.clone().or(self.transform.clone()),
        }
    }
}

/// 颜色
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// 字体粗细
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FontWeight {
    Thin,
    ExtraLight,
    Light,
    Normal,
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
    Black,
}

/// 内边距
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    pub fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub fn horizontal(v: f32) -> Self {
        Self {
            top: 0.0,
            right: v,
            bottom: 0.0,
            left: v,
        }
    }

    pub fn vertical(v: f32) -> Self {
        Self {
            top: v,
            right: 0.0,
            bottom: v,
            left: 0.0,
        }
    }
}

/// 边框
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: Color,
    pub style: BorderStyle,
}

/// 边框样式
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
}

/// 变换
#[derive(Debug, Clone, PartialEq)]
pub enum Transform {
    Translate { x: f32, y: f32 },
    Scale { x: f32, y: f32 },
    Rotate { angle: f32 },
}

/// 状态样式
#[derive(Debug, Clone, Default)]
pub struct StateStyle {
    pub hovered: Style,
    pub pressed: Style,
    pub disabled: Style,
    pub focused: Style,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_style_merge() {
        let s1 = Style {
            background_color: Some(Color::rgb(255, 0, 0)),
            ..Style::empty()
        };
        let s2 = Style {
            background_color: None,
            color: Some(Color::rgb(0, 0, 0)),
            ..Style::empty()
        };
        let merged = s1.merge(&s2);
        assert!(merged.background_color.is_some());
        assert!(merged.color.is_some());
    }
}
