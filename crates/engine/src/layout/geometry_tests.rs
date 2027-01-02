use ironside_core::geometry::{Point, Rect, Size};

use super::geometry::{ComputedGeometry, Constraints};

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
