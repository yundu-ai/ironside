//! Ironside 布局系统
//!
//! 基于 taffy 的布局算法和几何结果模型。

use ironside_geometry::Size;
pub use ironside_style::{FlexAlign, FlexDirection, FlexLayout, StackAlign, StackLayout};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constraints_default() {
        let c = Constraints::default();
        assert_eq!(c.min_width, 0.0);
    }

    #[test]
    fn test_layout_style_types_match_ironside_style() {
        use std::any::TypeId;

        assert_eq!(
            TypeId::of::<FlexLayout>(),
            TypeId::of::<ironside_style::FlexLayout>()
        );
        assert_eq!(
            TypeId::of::<FlexDirection>(),
            TypeId::of::<ironside_style::FlexDirection>()
        );
        assert_eq!(
            TypeId::of::<FlexAlign>(),
            TypeId::of::<ironside_style::FlexAlign>()
        );
        assert_eq!(
            TypeId::of::<StackLayout>(),
            TypeId::of::<ironside_style::StackLayout>()
        );
        assert_eq!(
            TypeId::of::<StackAlign>(),
            TypeId::of::<ironside_style::StackAlign>()
        );
    }
}
