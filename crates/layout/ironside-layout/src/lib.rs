//! Ironside 布局系统
//!
//! 基于 taffy 的布局算法和几何结果模型。

use ironside_geometry::Size;

/// 布局约束
#[derive(Debug, Clone, Copy)]
pub struct Constraints {
    pub min_width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub max_height: f32,
}

impl Constraints {
    /// 无约束
    pub fn loose() -> Self {
        Self {
            min_width: 0.0,
            max_width: f32::INFINITY,
            min_height: 0.0,
            max_height: f32::INFINITY,
        }
    }

    /// 紧凑约束
    pub fn tight(size: Size<f32>) -> Self {
        Self {
            min_width: size.width,
            max_width: size.width,
            min_height: size.height,
            max_height: size.height,
        }
    }

    /// 是否约束宽度
    pub fn has_fixed_width(&self) -> bool {
        self.min_width == self.max_width
    }

    /// 是否约束高度
    pub fn has_fixed_height(&self) -> bool {
        self.min_height == self.max_height
    }
}

impl Default for Constraints {
    fn default() -> Self {
        Self::loose()
    }
}

/// 布局结果
#[derive(Debug, Clone, Copy)]
pub struct BoxConstraints {
    pub size: Size<f32>,
    pub baseline: Option<f32>,
}

impl BoxConstraints {
    pub fn new(size: Size<f32>) -> Self {
        Self {
            size,
            baseline: None,
        }
    }

    pub fn with_baseline(size: Size<f32>, baseline: f32) -> Self {
        Self {
            size,
            baseline: Some(baseline),
        }
    }
}

/// Flex 布局
#[derive(Debug, Clone)]
pub struct FlexLayout {
    pub direction: FlexDirection,
    pub main_align: FlexAlign,
    pub cross_align: FlexAlign,
    pub gap: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum FlexDirection {
    Row,
    Column,
}

#[derive(Debug, Clone, Copy)]
pub enum FlexAlign {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

/// Stack 布局（垂直堆叠）
#[derive(Debug, Clone)]
pub struct StackLayout {
    pub align: StackAlign,
}

#[derive(Debug, Clone, Copy)]
pub enum StackAlign {
    Top,
    Center,
    Bottom,
}

impl Default for StackLayout {
    fn default() -> Self {
        Self {
            align: StackAlign::Top,
        }
    }
}

impl StackLayout {
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constraints_default() {
        let c = Constraints::default();
        assert_eq!(c.min_width, 0.0);
    }
}
