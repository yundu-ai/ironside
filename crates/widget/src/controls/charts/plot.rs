//! Shared axes, gridlines, legend panel, and scale helpers for chart controls.

use std::sync::Arc;

use ironside_core::component::{WidgetNode, WidgetSemantics};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{
    SemanticKey, SemanticRole, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
    TextModifiers,
};

use crate::theme::ThemeTokens;

use super::ChartSeries;

pub(super) fn series_color(idx: usize, explicit: Option<Color>, t: ThemeTokens) -> Color {
    explicit.unwrap_or_else(|| {
        let palette = [
            t.accent_primary,
            t.status_success,
            t.status_warning,
            t.status_danger,
            t.accent_hover,
            t.text_title,
        ];
        palette[idx % palette.len()]
    })
}

pub(super) fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

pub(super) fn bounds(series: &[ChartSeries], include_zero: bool) -> (f64, f64) {
    let mut lo = if include_zero { 0.0 } else { f64::INFINITY };
    let mut hi = if include_zero { 0.0 } else { f64::NEG_INFINITY };
    for s in series {
        for p in &s.points {
            let v = finite(p.value);
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        (0.0, 1.0)
    } else if (hi - lo).abs() < 1e-9 {
        (lo, lo + 1.0)
    } else {
        (lo, hi)
    }
}

pub(super) fn fmt_tick(v: f64) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

pub(super) fn vg_line(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Color,
    width: f32,
    label: Option<&str>,
) -> VectorPrimitive {
    VectorPrimitive::Line {
        x1,
        y1,
        x2,
        y2,
        stroke: Some(VectorColor::fixed(color)),
        stroke_width: Some(width),
        stroke_linecap: None,
        stroke_linejoin: None,
        label: label.map(str::to_string),
    }
}

pub(super) fn vg_circle(
    cx: f32,
    cy: f32,
    r: f32,
    color: Color,
    label: Option<String>,
) -> VectorPrimitive {
    VectorPrimitive::Circle {
        cx,
        cy,
        r,
        fill: Some(VectorColor::fixed(color)),
        stroke: None,
        stroke_width: None,
        stroke_linecap: None,
        stroke_linejoin: None,
        label,
    }
}

pub(super) fn vg_text(x: f32, y: f32, content: String, color: Color, size: f32) -> VectorPrimitive {
    VectorPrimitive::Text {
        x,
        y,
        content,
        fill: Some(VectorColor::fixed(color)),
        font_size: Some(size),
    }
}

pub(super) fn push_axes(
    prims: &mut Vec<VectorPrimitive>,
    (px, py, pw, ph): (f32, f32, f32, f32),
    (min_v, max_v): (f64, f64),
    labels: &[String],
    tokens: ThemeTokens,
) {
    let grid = Color::rgba(
        tokens.border_normal.r,
        tokens.border_normal.g,
        tokens.border_normal.b,
        80,
    );
    for step in 0..=2 {
        let frac = step as f32 / 2.0;
        let y = py + ph * frac;
        let val = max_v - (max_v - min_v) * f64::from(frac);
        if step < 2 {
            prims.push(vg_line(px, y, px + pw, y, grid, 1.0, None));
        }
        prims.push(vg_text(
            4.0,
            y + 4.0,
            fmt_tick(val),
            tokens.text_muted,
            10.0,
        ));
    }
    prims.push(vg_line(
        px,
        py,
        px,
        py + ph,
        tokens.border_normal,
        1.2,
        Some("y-axis"),
    ));
    prims.push(vg_line(
        px,
        py + ph,
        px + pw,
        py + ph,
        tokens.border_normal,
        1.2,
        Some("x-axis"),
    ));
    if !labels.is_empty() {
        let slot_w = pw / labels.len() as f32;
        for (i, label) in labels.iter().enumerate() {
            prims.push(vg_text(
                px + slot_w * (i as f32 + 0.15),
                py + ph + 14.0,
                label.clone(),
                tokens.text_muted,
                10.0,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn chart_panel(
    title: Option<&str>,
    vg: VectorGraphicData,
    width: f32,
    height: f32,
    series: &[ChartSeries],
    show_legend: bool,
    semantic_key: Option<&SemanticKey>,
    tokens: ThemeTokens,
) -> WidgetNode {
    let mut children = Vec::with_capacity(3);
    if let Some(t) = title {
        children.push(WidgetNode::text(t).with_style(Style {
            font_size: Some(13.0),
            text_modifiers: Some(TextModifiers::BOLD),
            color: Some(tokens.text_title),
            ..Style::default()
        }));
    }
    let summary = vg.description.clone().unwrap_or_default();
    let label = vg.title.clone();
    children.push(WidgetNode::vector_graphic(Arc::new(vg)).with_style(Style {
        width: Some(width),
        height: Some(height),
        color: Some(tokens.text_primary),
        ..Style::default()
    }));
    if show_legend && !series.is_empty() {
        let items: Vec<WidgetNode> = series
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let swatch = WidgetNode::container(vec![]).with_style(Style {
                    width: Some(10.0),
                    height: Some(10.0),
                    background_color: Some(series_color(idx, s.color, tokens)),
                    corner_radius: Some(2.0),
                    ..Style::default()
                });
                let name = WidgetNode::text(&s.name).with_style(Style {
                    font_size: Some(11.0),
                    color: Some(tokens.text_muted),
                    ..Style::default()
                });
                WidgetNode::container(vec![swatch, name]).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        cross_align: FlexAlign::Center,
                        gap: 5.0,
                        ..FlexLayout::default()
                    })),
                    ..Style::default()
                })
            })
            .collect();
        children.push(WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                cross_align: FlexAlign::Center,
                gap: 12.0,
                ..FlexLayout::default()
            })),
            ..Style::default()
        }));
    }

    let mut panel = WidgetNode::container(children).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            gap: 6.0,
            ..FlexLayout::default()
        })),
        padding: Some(Insets::all(10.0)),
        background_color: Some(tokens.surface_panel),
        border: Some(Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        }),
        corner_radius: Some(6.0),
        ..Style::default()
    });
    if let Some(key) = semantic_key {
        panel = panel.semantics(
            WidgetSemantics::new(key.clone(), SemanticRole::VectorGraphic)
                .with_label(label)
                .with_value(summary),
        );
    }
    panel
}
