use ironside_core::geometry::Point;
use ironside_core::scene::PathOp;
use ironside_core::semantic::{StrokeLineCap, StrokeLineJoin};
use ironside_core::style::Color;

use super::earcut::triangulate_polygon;
use super::flatten::{flatten_path_ops, flatten_svg_path_d};
use super::stroke::stroke_polyline;
use super::{tessellate_draw_call_path, tessellate_fill_subpaths};

fn triangles_area(tris: &[[f32; 2]]) -> f32 {
    assert_eq!(tris.len() % 3, 0);
    tris.chunks_exact(3)
        .map(|t| {
            0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1])
                - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]))
                .abs()
        })
        .sum()
}

#[test]
fn earcut_triangulates_convex_and_concave_polygons() {
    // Concave L-shape polygon.
    let l_shape = [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 10.0],
        [10.0, 10.0],
        [10.0, 40.0],
        [0.0, 40.0],
    ];
    let mut tris = Vec::new();
    assert!(triangulate_polygon(&l_shape, &mut tris));
    // 6 vertices => 4 triangles => 12 vertices.
    assert_eq!(tris.len(), 12);
    assert!((triangles_area(&tris) - 700.0).abs() < 1e-2);
}

#[test]
fn earcut_rejects_self_intersecting_bowtie_for_cpu_fallback() {
    let bowtie = [[0.0, 0.0], [20.0, 20.0], [20.0, 0.0], [0.0, 20.0]];
    let mut tris = Vec::new();
    assert!(!triangulate_polygon(&bowtie, &mut tris));
    assert!(tris.is_empty());
}

#[test]
fn earcut_bridges_single_and_multiple_holes_with_exact_area() {
    // 40x40 outer square (area 1600) minus 20x20 opposite-winding hole (area 400) => area 1200.
    let single_hole = flatten_svg_path_d(
        "M 0 0 L 40 0 L 40 40 L 0 40 Z M 10 10 L 10 30 L 30 30 L 30 10 Z",
        0.25,
    )
    .expect("valid single-hole compound svg path");
    assert_eq!(single_hole.len(), 2);
    let mut tris = Vec::new();
    assert!(tessellate_fill_subpaths(&single_hole, &mut tris));
    assert!(!tris.is_empty());
    assert!((triangles_area(&tris) - 1200.0).abs() < 1e-1);

    // 100x60 outer rect (6000) minus three 10x10 holes (300) => area 5700.
    let multi_hole = flatten_svg_path_d(
        "M 0 0 L 100 0 L 100 60 L 0 60 Z \
         M 15 15 L 15 25 L 25 25 L 25 15 Z \
         M 45 25 L 45 35 L 55 35 L 55 25 Z \
         M 75 15 L 75 25 L 85 25 L 85 15 Z",
        0.25,
    )
    .expect("valid multi-hole svg path");
    assert_eq!(multi_hole.len(), 4);
    tris.clear();
    assert!(tessellate_fill_subpaths(&multi_hole, &mut tris));
    assert!((triangles_area(&tris) - 5700.0).abs() < 1e-1);

    // Nested island inside a hole: 80x80 outer (6400) - 60x60 hole (3600) + 20x20 island (400) = 3200.
    let island = flatten_svg_path_d(
        "M 0 0 L 80 0 L 80 80 L 0 80 Z \
         M 10 10 L 10 70 L 70 70 L 70 10 Z \
         M 30 30 L 50 30 L 50 50 L 30 50 Z",
        0.25,
    )
    .expect("valid nested island svg path");
    tris.clear();
    assert!(tessellate_fill_subpaths(&island, &mut tris));
    assert!((triangles_area(&tris) - 3200.0).abs() < 1e-1);

    // Curved circular donut: pi * (40^2 - 20^2) = 1200 * pi ~= 3769.91.
    let curved_donut = flatten_svg_path_d(
        "M 90 50 A 40 40 0 1 1 10 50 A 40 40 0 1 1 90 50 Z \
         M 70 50 A 20 20 0 1 0 30 50 A 20 20 0 1 0 70 50 Z",
        0.25,
    )
    .expect("valid curved circular donut");
    tris.clear();
    assert!(tessellate_fill_subpaths(&curved_donut, &mut tris));
    let expected_ring_area = std::f32::consts::PI * (40.0 * 40.0 - 20.0 * 20.0);
    assert!(
        (triangles_area(&tris) - expected_ring_area).abs() < 40.0,
        "curved donut area mismatch: got {}, expected ~{expected_ring_area}",
        triangles_area(&tris)
    );
}

#[test]
fn crossing_subpath_boundaries_still_fall_back_to_cpu() {
    // Two overlapping squares whose edges intersect cannot be bridged as strict holes.
    let crossing = flatten_svg_path_d(
        "M 0 0 L 30 0 L 30 30 L 0 30 Z M 15 15 L 45 15 L 45 45 L 15 45 Z",
        0.25,
    )
    .expect("valid crossing svg path");
    let mut tris = Vec::new();
    assert!(!tessellate_fill_subpaths(&crossing, &mut tris));
    assert!(tris.is_empty());
}

#[test]
fn bezier_flattening_and_stroke_extrusion_emit_valid_triangles() {
    let ops = vec![
        PathOp::MoveTo(Point::new(10.0, 50.0)),
        PathOp::QuadraticCurveTo {
            control: Point::new(50.0, 5.0),
            end: Point::new(90.0, 50.0),
        },
        PathOp::CubicCurveTo {
            control1: Point::new(110.0, 80.0),
            control2: Point::new(40.0, 95.0),
            end: Point::new(10.0, 50.0),
        },
        PathOp::ClosePath,
    ];
    let subpaths = flatten_path_ops(&ops, 0.25).expect("flattened curves");
    assert_eq!(subpaths.len(), 1);
    assert!(subpaths[0].closed);
    assert!(subpaths[0].points.len() > 8);

    let mut stroke_tris = Vec::new();
    stroke_polyline(
        &subpaths[0].points,
        true,
        4.0,
        StrokeLineCap::Round,
        StrokeLineJoin::Round,
        &mut stroke_tris,
    );
    assert!(!stroke_tris.is_empty());
    assert_eq!(stroke_tris.len() % 3, 0);

    let mut verts = Vec::new();
    assert!(tessellate_draw_call_path(
        &ops,
        Some(Color::rgb(20, 140, 220)),
        Color::rgb(250, 200, 30),
        3.0,
        None,
        1.0,
        true,
        1.0,
        [160.0, 120.0],
        &mut verts,
    ));
    assert!(!verts.is_empty());
    assert_eq!(verts.len() % 3, 0);
    assert!(
        verts
            .iter()
            .all(|v| v.local_pos[0].is_finite() && v.local_pos[1].is_finite())
    );
}
