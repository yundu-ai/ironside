use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Point<T = f32> {
    pub x: T,
    pub y: T,
}

impl<T> Point<T> {
    pub fn new(x: T, y: T) -> Self {
        Self { x, y }
    }
}

impl Point<f32> {
    pub fn zero() -> Self {
        Self { x: 0.0, y: 0.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Size<T = f32> {
    pub width: T,
    pub height: T,
}

impl<T> Size<T> {
    pub fn new(width: T, height: T) -> Self {
        Self { width, height }
    }
}

impl Size<f32> {
    pub fn zero() -> Self {
        Self {
            width: 0.0,
            height: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Rect<T = f32> {
    pub x: T,
    pub y: T,
    pub width: T,
    pub height: T,
}

impl<T> Rect<T> {
    pub fn new(x: T, y: T, width: T, height: T) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

impl Rect<f32> {
    pub fn zero() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }
    }

    pub fn point_size(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self::new(x, y, width, height)
    }

    /// Returns `true` if `point` lies within the rectangle, inclusive of all four edges.
    pub fn contains(&self, point: Point<f32>) -> bool {
        point.x >= self.x
            && point.x <= self.x + self.width
            && point.y >= self.y
            && point.y <= self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Insets<T = f32> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T> Insets<T> {
    pub fn new(top: T, right: T, bottom: T, left: T) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }
}

impl Insets<f32> {
    pub fn zero() -> Self {
        Self {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        }
    }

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

/// Direction-independent box insets (`top`, `end`, `bottom`, `start`) resolved to physical
/// [`Insets`] based on whether the active layout direction is RTL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogicalInsets<T = f32> {
    pub top: T,
    pub end: T,
    pub bottom: T,
    pub start: T,
}

impl<T> LogicalInsets<T> {
    pub const fn new(top: T, end: T, bottom: T, start: T) -> Self {
        Self {
            top,
            end,
            bottom,
            start,
        }
    }

    /// Resolves logical `start`/`end` sides into physical `left`/`right` [`Insets`].
    ///
    /// In LTR (`is_rtl == false`), `start -> left` and `end -> right`.
    /// In RTL (`is_rtl == true`), `start -> right` and `end -> left`.
    pub fn resolve(self, is_rtl: bool) -> Insets<T> {
        if is_rtl {
            Insets {
                top: self.top,
                right: self.start,
                bottom: self.bottom,
                left: self.end,
            }
        } else {
            Insets {
                top: self.top,
                right: self.end,
                bottom: self.bottom,
                left: self.start,
            }
        }
    }
}

impl LogicalInsets<f32> {
    pub const fn zero() -> Self {
        Self {
            top: 0.0,
            end: 0.0,
            bottom: 0.0,
            start: 0.0,
        }
    }

    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            end: v,
            bottom: v,
            start: v,
        }
    }

    /// Sets both logical inline sides (`start` and `end`) to `v`, with `top = bottom = 0.0`.
    pub const fn inline(v: f32) -> Self {
        Self {
            top: 0.0,
            end: v,
            bottom: 0.0,
            start: v,
        }
    }

    /// Sets both block sides (`top` and `bottom`) to `v`, with `start = end = 0.0`.
    pub const fn block(v: f32) -> Self {
        Self {
            top: v,
            end: 0.0,
            bottom: v,
            start: 0.0,
        }
    }

    /// Symmetric inline (`start`/`end`) and block (`top`/`bottom`) logical insets.
    pub const fn xy(inline: f32, block: f32) -> Self {
        Self {
            top: block,
            end: inline,
            bottom: block,
            start: inline,
        }
    }

    pub const fn start(v: f32) -> Self {
        Self {
            top: 0.0,
            end: 0.0,
            bottom: 0.0,
            start: v,
        }
    }

    pub const fn end(v: f32) -> Self {
        Self {
            top: 0.0,
            end: v,
            bottom: 0.0,
            start: 0.0,
        }
    }

    pub const fn into_optional(self) -> LogicalInsets<Option<f32>> {
        LogicalInsets {
            top: Some(self.top),
            end: Some(self.end),
            bottom: Some(self.bottom),
            start: Some(self.start),
        }
    }
}

impl From<LogicalInsets<f32>> for LogicalInsets<Option<f32>> {
    fn from(value: LogicalInsets<f32>) -> Self {
        value.into_optional()
    }
}

impl LogicalInsets<Option<f32>> {
    pub const fn none() -> Self {
        Self {
            top: None,
            end: None,
            bottom: None,
            start: None,
        }
    }

    pub const fn with_top(mut self, v: f32) -> Self {
        self.top = Some(v);
        self
    }

    pub const fn with_end(mut self, v: f32) -> Self {
        self.end = Some(v);
        self
    }

    pub const fn with_bottom(mut self, v: f32) -> Self {
        self.bottom = Some(v);
        self
    }

    pub const fn with_start(mut self, v: f32) -> Self {
        self.start = Some(v);
        self
    }

    /// Merges two optional logical inset sets side-by-side (`source` overrides set sides on `self`).
    pub const fn merge(&self, source: &Self) -> Self {
        Self {
            top: match source.top {
                Some(v) => Some(v),
                None => self.top,
            },
            end: match source.end {
                Some(v) => Some(v),
                None => self.end,
            },
            bottom: match source.bottom {
                Some(v) => Some(v),
                None => self.bottom,
            },
            start: match source.start {
                Some(v) => Some(v),
                None => self.start,
            },
        }
    }
}

/// 2D affine transform matrix mapping `(x, y)` to `(a * x + c * y + e, b * x + d * y + f)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Transform {
    pub fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn translate(x: f32, y: f32) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: x,
            f: y,
        }
    }

    pub fn scale(scale_x: f32, scale_y: f32) -> Self {
        Self {
            a: scale_x,
            b: 0.0,
            c: 0.0,
            d: scale_y,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Horizontally mirrors geometry across the vertical center axis of `rect`
    /// (`x' = 2 * rect.x + rect.width - x`, `y' = y`, `scale_x = -1.0`).
    pub fn flip_horizontal_in_rect(rect: Rect<f32>) -> Self {
        Self {
            a: -1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 2.0 * rect.x + rect.width,
            f: 0.0,
        }
    }

    /// Rotation transform by `angle` in radians.
    pub fn rotate(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn transform_point(&self, point: Point<f32>) -> Point<f32> {
        Point {
            x: self.a * point.x + self.c * point.y + self.e,
            y: self.b * point.x + self.d * point.y + self.f,
        }
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::identity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rect_contains() {
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert!(rect.contains(Point::new(50.0, 50.0)));
        assert!(!rect.contains(Point::new(150.0, 150.0)));
    }

    #[test]
    fn test_transform_identity() {
        let p = Point::new(10.0, 20.0);
        let t = Transform::identity();
        let result = t.transform_point(p);
        assert_eq!(result.x, 10.0);
        assert_eq!(result.y, 20.0);
    }

    #[test]
    fn test_geometry_defaults_and_insets_helpers() {
        assert_eq!(Point::<f32>::default(), Point::zero());
        assert_eq!(Size::<f32>::default(), Size::zero());
        assert_eq!(Rect::<f32>::default(), Rect::zero());
        assert_eq!(Insets::<f32>::default(), Insets::zero());
        assert_eq!(Insets::horizontal(8.0), Insets::new(0.0, 8.0, 0.0, 8.0));
        assert_eq!(Insets::vertical(12.0), Insets::new(12.0, 0.0, 12.0, 0.0));
    }

    #[test]
    fn test_transform_rotate_quarter_turn() {
        let t = Transform::rotate(std::f32::consts::FRAC_PI_2);
        let rotated = t.transform_point(Point::new(1.0, 0.0));
        assert!(rotated.x.abs() < 1e-6);
        assert!((rotated.y - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_logical_insets_resolve_ltr_and_rtl() {
        let insets = LogicalInsets::new(2.0, 8.0, 4.0, 16.0);
        assert_eq!(insets.resolve(false), Insets::new(2.0, 8.0, 4.0, 16.0));
        assert_eq!(insets.resolve(true), Insets::new(2.0, 16.0, 4.0, 8.0));

        assert_eq!(
            LogicalInsets::inline(6.0),
            LogicalInsets::new(0.0, 6.0, 0.0, 6.0)
        );
        assert_eq!(
            LogicalInsets::block(10.0),
            LogicalInsets::new(10.0, 0.0, 10.0, 0.0)
        );
        assert_eq!(
            LogicalInsets::xy(12.0, 6.0),
            LogicalInsets::new(6.0, 12.0, 6.0, 12.0)
        );

        let merged = LogicalInsets::<Option<f32>>::none()
            .with_start(12.0)
            .with_top(4.0)
            .merge(&LogicalInsets::none().with_end(8.0));
        assert_eq!(
            merged,
            LogicalInsets::new(Some(4.0), Some(8.0), None, Some(12.0))
        );
    }

    #[test]
    fn test_transform_flip_horizontal_in_rect() {
        let rect = Rect::new(20.0, 10.0, 40.0, 24.0);
        let flip = Transform::flip_horizontal_in_rect(rect);
        assert_eq!(flip.a, -1.0);
        assert_eq!(flip.d, 1.0);
        assert_eq!(
            flip.transform_point(Point::new(20.0, 15.0)),
            Point::new(60.0, 15.0)
        );
        assert_eq!(
            flip.transform_point(Point::new(60.0, 15.0)),
            Point::new(20.0, 15.0)
        );
        assert_eq!(
            flip.transform_point(Point::new(40.0, 15.0)),
            Point::new(40.0, 15.0)
        );
    }
}
