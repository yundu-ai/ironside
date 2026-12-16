use ironside_core::geometry::{Point, Rect, Size};

/// Min/max logical size bounds passed from parent to child during layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constraints {
    pub min_width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub max_height: f32,
}

impl Constraints {
    /// Unbounded constraints (`min = 0`, `max = ∞`).
    pub fn loose() -> Self {
        Self {
            min_width: 0.0,
            max_width: f32::INFINITY,
            min_height: 0.0,
            max_height: f32::INFINITY,
        }
    }

    /// Fixed constraints with `min == max == size`.
    pub fn tight(size: Size<f32>) -> Self {
        Self {
            min_width: size.width,
            max_width: size.width,
            min_height: size.height,
            max_height: size.height,
        }
    }

    /// Constraints with `min = 0` and the given upper bounds.
    pub fn bounded(max_width: f32, max_height: f32) -> Self {
        Self {
            min_width: 0.0,
            max_width,
            min_height: 0.0,
            max_height,
        }
    }

    /// Returns `true` when width bounds are finite and equal.
    pub fn has_fixed_width(&self) -> bool {
        self.min_width.is_finite() && self.max_width.is_finite() && self.min_width == self.max_width
    }

    /// Returns `true` when height bounds are finite and equal.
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

/// Computed node geometry in global logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ComputedGeometry {
    pub rect: Rect<f32>,
    pub baseline: Option<f32>,
}

impl ComputedGeometry {
    pub fn new(rect: Rect<f32>) -> Self {
        Self {
            rect,
            baseline: None,
        }
    }

    pub fn with_baseline(rect: Rect<f32>, baseline: f32) -> Self {
        Self {
            rect,
            baseline: Some(baseline),
        }
    }

    pub fn position(&self) -> Point<f32> {
        Point::new(self.rect.x, self.rect.y)
    }

    pub fn size(&self) -> Size<f32> {
        Size::new(self.rect.width, self.rect.height)
    }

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
