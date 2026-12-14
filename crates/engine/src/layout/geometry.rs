use ironside_core::geometry::{Point, Rect, Size};

/// 布局约束（父节点向子节点传递的尺寸范围）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraints {
    pub min_width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub max_height: f32,
}

impl Constraints {
    /// 无约束（min = 0, max = ∞）。
    pub fn loose() -> Self {
        Self {
            min_width: 0.0,
            max_width: f32::INFINITY,
            min_height: 0.0,
            max_height: f32::INFINITY,
        }
    }

    /// 紧凑约束（min == max == size）。
    pub fn tight(size: Size<f32>) -> Self {
        Self {
            min_width: size.width,
            max_width: size.width,
            min_height: size.height,
            max_height: size.height,
        }
    }

    /// 有界松散约束（min = 0, max = 给定上限）。
    pub fn bounded(max_width: f32, max_height: f32) -> Self {
        Self {
            min_width: 0.0,
            max_width,
            min_height: 0.0,
            max_height,
        }
    }

    /// 宽度是否为固定约束。
    pub fn has_fixed_width(&self) -> bool {
        self.min_width.is_finite() && self.max_width.is_finite() && self.min_width == self.max_width
    }

    /// 高度是否为固定约束。
    pub fn has_fixed_height(&self) -> bool {
        self.min_height.is_finite()
            && self.max_height.is_finite()
            && self.min_height == self.max_height
    }
}

impl Default for Constraints {
    fn default() -> Self {
        Self::loose()
    }
}

impl From<Size<f32>> for Constraints {
    fn from(size: Size<f32>) -> Self {
        Self::tight(size)
    }
}

/// 布局引擎输出的节点几何结果（全局逻辑坐标）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ComputedGeometry {
    pub rect: Rect<f32>,
    pub baseline: Option<f32>,
}

impl ComputedGeometry {
    /// 创建不带基线的计算几何结果。
    pub fn new(rect: Rect<f32>) -> Self {
        Self {
            rect,
            baseline: None,
        }
    }

    /// 创建携带基线偏移的计算几何结果。
    pub fn with_baseline(rect: Rect<f32>, baseline: f32) -> Self {
        Self {
            rect,
            baseline: Some(baseline),
        }
    }

    /// 节点左上角的全局逻辑坐标。
    pub fn position(&self) -> Point<f32> {
        Point::new(self.rect.x, self.rect.y)
    }

    /// 节点的逻辑尺寸。
    pub fn size(&self) -> Size<f32> {
        Size::new(self.rect.width, self.rect.height)
    }

    /// 判断给定逻辑坐标点是否落在节点矩形范围内。
    pub fn contains(&self, point: Point<f32>) -> bool {
        self.rect.contains(point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constraints_constructors() {
        let loose = Constraints::default();
        assert_eq!(loose, Constraints::loose());
        assert_eq!(loose.min_width, 0.0);
        assert!(loose.max_width.is_infinite());
        assert!(!loose.has_fixed_width());
        assert!(!loose.has_fixed_height());

        let tight = Constraints::tight(Size::new(800.0, 600.0));
        assert!(tight.has_fixed_width());
        assert!(tight.has_fixed_height());
        assert_eq!(tight.min_width, 800.0);
        assert_eq!(tight.max_height, 600.0);
        assert_eq!(Constraints::from(Size::new(800.0, 600.0)), tight);

        let bounded = Constraints::bounded(400.0, 300.0);
        assert_eq!(bounded.min_width, 0.0);
        assert_eq!(bounded.max_width, 400.0);
        assert_eq!(bounded.min_height, 0.0);
        assert_eq!(bounded.max_height, 300.0);
        assert!(!bounded.has_fixed_width());
        assert!(!bounded.has_fixed_height());
    }

    #[test]
    fn test_computed_geometry_helpers() {
        let rect = Rect::new(10.0, 20.0, 100.0, 40.0);
        let geom = ComputedGeometry::new(rect);
        assert_eq!(geom.position(), Point::new(10.0, 20.0));
        assert_eq!(geom.size(), Size::new(100.0, 40.0));
        assert_eq!(geom.baseline, None);
        assert!(geom.contains(Point::new(50.0, 30.0)));
        assert!(!geom.contains(Point::new(5.0, 30.0)));

        let with_base = ComputedGeometry::with_baseline(rect, 16.0);
        assert_eq!(with_base.baseline, Some(16.0));
    }
}
