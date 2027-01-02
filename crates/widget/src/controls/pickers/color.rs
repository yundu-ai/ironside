//! RGB + swatch [`ColorPicker`] control built on themed [`Slider`]s.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, Color, CursorShape, FlexAlign, FlexDirection, FlexLayout, FontWeight,
    LayoutMode, Style,
};
use ironside_reactivity::{Effect, Signal};

use crate::controls::forms::slider::Slider;
use crate::theme::current_theme_tokens;

type ColorCallback = Rc<dyn Fn(Color)>;

/// Default preset swatch palette for [`ColorPicker`].
pub const DEFAULT_COLOR_PALETTE: [Color; 8] = [
    Color::rgb(239, 68, 68),
    Color::rgb(245, 158, 11),
    Color::rgb(34, 197, 94),
    Color::rgb(20, 184, 166),
    Color::rgb(59, 130, 246),
    Color::rgb(99, 102, 241),
    Color::rgb(168, 85, 247),
    Color::rgb(236, 72, 153),
];

/// Formats a [`Color`] as an uppercase `"#RRGGBB"` hex string.
pub fn format_hex(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

/// Interactive RGB [`ColorPicker`] featuring a live preview swatch, `#RRGGBB` hex label,
/// three themed [`Slider`]s (`0..=255`), and clickable preset palette swatches.
pub struct ColorPicker {
    color: Signal<Color>,
    palette: Vec<Color>,
    slider_width: f32,
    label: Option<String>,
    on_change: Option<ColorCallback>,
    semantic_key: Option<SemanticKey>,
}

impl ColorPicker {
    pub fn new(color: Signal<Color>) -> Self {
        Self {
            color,
            palette: DEFAULT_COLOR_PALETTE.to_vec(),
            slider_width: 180.0,
            label: None,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn palette(mut self, palette: Vec<Color>) -> Self {
        self.palette = palette;
        self
    }

    pub fn slider_width(mut self, width: f32) -> Self {
        self.slider_width = width.max(80.0);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_change(mut self, f: impl Fn(Color) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct ColorPreviewHeader {
    color: Signal<Color>,
    label: Option<String>,
    semantic_key: Option<SemanticKey>,
}

impl Component for ColorPreviewHeader {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let cur = self.color.get();

        let hex = format_hex(cur);
        let swatch = WidgetNode::container(Vec::new()).with_style(Style {
            width: Some(36.0),
            height: Some(36.0),
            background_color: Some(cur),
            border: Some(Border {
                width: 1.5,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            ..Style::default()
        });

        let mut text_col = vec![WidgetNode::text(hex.clone()).with_style(Style {
            color: Some(tokens.text_title),
            font_size: Some(14.0),
            font_weight: Some(FontWeight::Bold),
            font_family: Some("monospace".into()),
            ..Style::empty()
        })];
        text_col.push(
            WidgetNode::text(format!("RGB({}, {}, {})", cur.r, cur.g, cur.b)).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(11.0),
                ..Style::empty()
            }),
        );

        let info = WidgetNode::container(text_col).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Start,
                gap: 2.0,
            })),
            ..Style::default()
        });

        let mut row = WidgetNode::container(vec![swatch, info]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 10.0,
            })),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Color).with_value(hex);
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            row = row.semantics(sem);
        }
        row
    }
}

struct ChannelReadout {
    value: Signal<f32>,
}

impl Component for ChannelReadout {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let val = self.value.get().round().clamp(0.0, 255.0) as u8;
        WidgetNode::text(format!("{val:3}")).with_style(Style {
            color: Some(tokens.text_muted),
            font_size: Some(12.0),
            font_family: Some("monospace".into()),
            width: Some(28.0),
            ..Style::empty()
        })
    }
}

struct PaletteSwatchButton {
    swatch: Color,
    color: Signal<Color>,
    r_sig: Signal<f32>,
    g_sig: Signal<f32>,
    b_sig: Signal<f32>,
    on_change: Option<ColorCallback>,
}

impl Component for PaletteSwatchButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let swatch = self.swatch;
        let color = self.color;
        let r_sig = self.r_sig;
        let g_sig = self.g_sig;
        let b_sig = self.b_sig;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => is_activate_key(&k.key),
                _ => false,
            };
            if activated {
                r_sig.set(swatch.r as f32);
                g_sig.set(swatch.g as f32);
                b_sig.set(swatch.b as f32);
                color.set(swatch);
                if let Some(cb) = &on_change {
                    cb(swatch);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let active = self.color.get() == self.swatch;
        WidgetNode::container(Vec::new()).with_style(Style {
            width: Some(22.0),
            height: Some(22.0),
            background_color: Some(self.swatch),
            border: Some(Border {
                width: 2.0,
                color: if active || ctx.is_focused() {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

impl Component for ColorPicker {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let (r_sig, g_sig, b_sig) = ctx.use_state("rgb_channels", || {
            let initial = self.color.get_untracked();
            let r = Signal::new(initial.r as f32);
            let g = Signal::new(initial.g as f32);
            let b = Signal::new(initial.b as f32);
            let c_watch = self.color;
            let (r_w, g_w, b_w) = (r, g, b);
            let _ = Effect::new(move || {
                let cur = c_watch.get();
                r_w.set_if_changed(cur.r as f32);
                g_w.set_if_changed(cur.g as f32);
                b_w.set_if_changed(cur.b as f32);
            });
            (r, g, b)
        });

        let header = WidgetNode::keyed_component(
            "color-preview",
            ColorPreviewHeader {
                color: self.color,
                label: self.label.clone(),
                semantic_key: self.semantic_key.clone(),
            },
        );

        let build_channel_row =
            |code: &'static str, name: &'static str, channel_sig: Signal<f32>, channel_idx: u8| {
                let color = self.color;
                let on_change = self.on_change.clone();
                let mut slider = Slider::new(channel_sig, 0.0, 255.0)
                    .step(1.0)
                    .width(self.slider_width)
                    .label(name)
                    .on_change(move |v| {
                        let byte = v.round().clamp(0.0, 255.0) as u8;
                        let mut c = color.get();
                        match channel_idx {
                            0 => c.r = byte,
                            1 => c.g = byte,
                            _ => c.b = byte,
                        }
                        color.set(c);
                        if let Some(cb) = &on_change {
                            cb(c);
                        }
                    });
                if let Some(base) = &self.semantic_key
                    && let Ok(sub_key) =
                        SemanticKey::new(format!("{}/{}", base.as_str(), code.to_ascii_lowercase()))
                {
                    slider = slider.semantic_key(sub_key);
                }
                WidgetNode::container(vec![
                    WidgetNode::text(code).with_style(Style {
                        color: Some(tokens.text_primary),
                        font_size: Some(12.0),
                        font_weight: Some(FontWeight::Bold),
                        width: Some(16.0),
                        ..Style::empty()
                    }),
                    WidgetNode::keyed_component(format!("color-slider-{code}"), slider),
                    WidgetNode::keyed_component(
                        format!("color-val-{code}"),
                        ChannelReadout { value: channel_sig },
                    ),
                ])
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Center,
                        gap: 8.0,
                    })),
                    ..Style::default()
                })
            };

        let mut children = vec![
            header,
            build_channel_row("R", "Red", r_sig, 0),
            build_channel_row("G", "Green", g_sig, 1),
            build_channel_row("B", "Blue", b_sig, 2),
        ];

        if !self.palette.is_empty() {
            let swatches: Vec<WidgetNode> = self
                .palette
                .iter()
                .enumerate()
                .map(|(idx, &swatch)| {
                    WidgetNode::keyed_component(
                        format!("color-swatch-{idx}"),
                        PaletteSwatchButton {
                            swatch,
                            color: self.color,
                            r_sig,
                            g_sig,
                            b_sig,
                            on_change: self.on_change.clone(),
                        },
                    )
                })
                .collect();
            children.push(WidgetNode::container(swatches).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Center,
                    gap: 6.0,
                })),
                ..Style::default()
            }));
        }

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            padding: Some(Insets::all(10.0)),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(8.0),
            ..Style::default()
        })
    }
}
