//! Grouped mobile/settings form layout components: [`Form`], [`FormSection`], and [`FormRow`].

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, FontWeight, GridLayout, GridTrack,
    LayoutMode, Overflow, Style,
};

use crate::theme::current_theme_tokens;

type NodeBuilder = Rc<dyn Fn(&mut BuildContext) -> WidgetNode>;

const DEFAULT_SECTION_RADIUS: f32 = 12.0;
const DEFAULT_FORM_GAP: f32 = 20.0;

/// Single labeled row inside a grouped [`FormSection`].
///
/// The trailing `control` is stored as a reactive builder (`Rc<dyn Fn(&mut BuildContext) -> WidgetNode>`)
/// so the row rebuilds cleanly on theme and signal updates.
pub struct FormRow {
    label: String,
    subtitle: Option<String>,
    control: NodeBuilder,
    trailing_chevron: bool,
    semantic_key: Option<SemanticKey>,
}

impl FormRow {
    pub fn new(
        label: impl Into<String>,
        control: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            subtitle: None,
            control: Rc::new(control),
            trailing_chevron: false,
            semantic_key: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn trailing_chevron(mut self, show: bool) -> Self {
        self.trailing_chevron = show;
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    fn build_node(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let mut label_children = vec![WidgetNode::text(self.label.clone()).with_style(Style {
            color: Some(tokens.text_primary),
            font_size: Some(14.0),
            font_weight: Some(FontWeight::Medium),
            ..Style::empty()
        })];
        if let Some(subtitle) = &self.subtitle {
            label_children.push(WidgetNode::text(subtitle.clone()).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(12.0),
                ..Style::empty()
            }));
        }

        let label_col = WidgetNode::container(label_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Start,
                gap: 2.0,
            })),
            flex_grow: Some(1.0),
            ..Style::default()
        });

        let mut trailing_children = vec![(self.control)(ctx)];
        if self.trailing_chevron {
            trailing_children.push(WidgetNode::text("›").with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(16.0),
                font_weight: Some(FontWeight::SemiBold),
                ..Style::empty()
            }));
        }
        let trailing = WidgetNode::container(trailing_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::End,
                cross_align: FlexAlign::Center,
                gap: 6.0,
            })),
            flex_shrink: Some(0.0),
            ..Style::default()
        });

        let mut row = WidgetNode::container(vec![label_col, trailing]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 12.0,
            })),
            min_height: Some(44.0),
            padding: Some(Insets::new(10.0, 14.0, 10.0, 14.0)),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            row = row.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Row).with_label(self.label.clone()),
            );
        }
        row
    }
}

impl Component for FormRow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.build_node(ctx)
    }
}

/// Grouped section card containing [`FormRow`] entries separated by crisp horizontal dividers.
pub struct FormSection {
    header: Option<String>,
    footer: Option<String>,
    rows: Vec<FormRow>,
    responsive_min_col_width: Option<f32>,
    semantic_key: Option<SemanticKey>,
}

impl Default for FormSection {
    fn default() -> Self {
        Self::new()
    }
}

impl FormSection {
    pub fn new() -> Self {
        Self {
            header: None,
            footer: None,
            rows: Vec::new(),
            responsive_min_col_width: None,
            semantic_key: None,
        }
    }

    pub fn header(mut self, header: impl Into<String>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    pub fn row(mut self, row: FormRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = FormRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Enables a CSS Grid `auto-fit` multi-column responsive layout (`repeat(auto-fit, minmax(min_col_width, 1fr))`)
    /// with `min_width: 0` on child rows to prevent flex-row squeezing.
    pub fn responsive_columns(mut self, min_col_width: f32) -> Self {
        self.responsive_min_col_width = Some(min_col_width.max(1.0));
        self
    }

    fn build_node(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let mut children = Vec::new();
        if let Some(header) = &self.header {
            children.push(WidgetNode::text(header.to_uppercase()).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(12.0),
                font_weight: Some(FontWeight::SemiBold),
                letter_spacing: Some(0.4),
                padding: Some(Insets::new(0.0, 14.0, 2.0, 14.0)),
                ..Style::empty()
            }));
        }

        let (card_layout, card_items) = if let Some(min_px) = self.responsive_min_col_width {
            let items = self
                .rows
                .iter()
                .map(|row| {
                    row.build_node(ctx).merge_style(Style {
                        min_width: Some(0.0),
                        ..Style::empty()
                    })
                })
                .collect::<Vec<_>>();
            (
                LayoutMode::Grid(GridLayout {
                    columns: vec![GridTrack::AutoFit { min_px }],
                    rows: Vec::new(),
                    column_gap: 12.0,
                    row_gap: 8.0,
                }),
                items,
            )
        } else {
            let mut items = Vec::with_capacity(self.rows.len().saturating_mul(2));
            for (idx, row) in self.rows.iter().enumerate() {
                if idx > 0 {
                    items.push(
                        WidgetNode::container(Vec::new()).with_style(
                            Style::default()
                                .height(1.0)
                                .margin_start(14.0)
                                .bg(tokens.border_normal)
                                .opacity(0.35),
                        ),
                    );
                }
                items.push(row.build_node(ctx));
            }
            (
                LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: 0.0,
                }),
                items,
            )
        };

        children.push(WidgetNode::container(card_items).with_style(Style {
            layout: Some(card_layout),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(DEFAULT_SECTION_RADIUS),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        }));

        if let Some(footer) = &self.footer {
            children.push(WidgetNode::text(footer.clone()).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(12.0),
                padding: Some(Insets::new(2.0, 14.0, 0.0, 14.0)),
                ..Style::empty()
            }));
        }

        let mut section = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 6.0,
            })),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let mut sem = WidgetSemantics::new(key.clone(), SemanticRole::Section);
            if let Some(header) = &self.header {
                sem = sem.with_label(header.clone());
            }
            section = section.semantics(sem);
        }
        section
    }
}

impl Component for FormSection {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.build_node(ctx)
    }
}

/// Top-level grouped [`Form`] container stacking [`FormSection`] cards vertically.
pub struct Form {
    sections: Vec<FormSection>,
    padding: Insets,
    gap: f32,
    scrollable: bool,
    semantic_key: Option<SemanticKey>,
}

impl Default for Form {
    fn default() -> Self {
        Self::new()
    }
}

impl Form {
    pub fn new() -> Self {
        Self {
            sections: Vec::new(),
            padding: Insets::all(16.0),
            gap: DEFAULT_FORM_GAP,
            scrollable: true,
            semantic_key: None,
        }
    }

    pub fn section(mut self, section: FormSection) -> Self {
        self.sections.push(section);
        self
    }

    pub fn sections(mut self, sections: impl IntoIterator<Item = FormSection>) -> Self {
        self.sections.extend(sections);
        self
    }

    pub fn padding(mut self, padding: Insets) -> Self {
        self.padding = padding;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Form {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let section_nodes: Vec<WidgetNode> =
            self.sections.iter().map(|s| s.build_node(ctx)).collect();

        let mut container = WidgetNode::container(section_nodes).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: self.gap,
            })),
            padding: Some(self.padding),
            background_color: Some(tokens.surface_canvas),
            overflow_y: self.scrollable.then_some(Overflow::Scroll),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            container = container.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Form).with_label("Form"),
            );
        }
        container
    }
}
