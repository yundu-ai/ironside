//! Calendar popup header, weekday row, and clickable day cells used by [`super::DatePicker`].

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
    WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, BoxShadow, Color, CursorShape, FlexAlign, FlexDirection, FlexLayout,
    FontWeight, GridLayout, GridTrack, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use super::simple_date::SimpleDate;

pub(super) type DateCallback = Rc<dyn Fn(SimpleDate)>;

const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

struct MonthNavButton {
    symbol: &'static str,
    next_month: bool,
    view_month: Signal<SimpleDate>,
    focused_day: Signal<SimpleDate>,
    semantic_key: Option<SemanticKey>,
}

impl Component for MonthNavButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let next_month = self.next_month;
        let view_month = self.view_month;
        let focused_day = self.focused_day;
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let cur = view_month.get();
                let target = if next_month {
                    cur.next_month()
                } else {
                    cur.prev_month()
                };
                view_month.set(SimpleDate::new(target.year, target.month, 1));
                let fd = focused_day.get();
                focused_day.set(SimpleDate::new(target.year, target.month, fd.day));
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut node =
            WidgetNode::container(vec![WidgetNode::text(self.symbol).with_style(Style {
                color: Some(tokens.text_primary),
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            })])
            .with_style(Style {
                padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
                background_color: Some(tokens.surface_control),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(4.0),
                cursor: Some(CursorShape::Pointer),
                ..Style::default()
            });
        if let Some(key) = &self.semantic_key {
            let label = if self.next_month {
                "Next Month"
            } else {
                "Previous Month"
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Button).with_label(label),
            );
        }
        node
    }
}

struct CalendarDayCell {
    date: SimpleDate,
    is_selected: bool,
    is_focused: bool,
    selected: Signal<SimpleDate>,
    focused_day: Signal<SimpleDate>,
    open: Signal<bool>,
    on_change: Option<DateCallback>,
}

impl Component for CalendarDayCell {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let date = self.date;
        let selected = self.selected;
        let focused_day = self.focused_day;
        let open = self.open;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                selected.set(date);
                focused_day.set(date);
                open.set(false);
                if let Some(cb) = &on_change {
                    cb(date);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let bg = if self.is_selected {
            tokens.accent_primary
        } else if self.is_focused {
            tokens.surface_control
        } else {
            tokens.surface_popup
        };
        let fg = if self.is_selected {
            tokens.text_on_accent
        } else {
            tokens.text_primary
        };
        WidgetNode::container(vec![
            WidgetNode::text(format!("{}", self.date.day)).with_style(Style {
                color: Some(fg),
                font_size: Some(12.0),
                font_weight: self.is_selected.then_some(FontWeight::Bold),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
            width: Some(32.0),
            height: Some(26.0),
            background_color: Some(bg),
            border: Some(Border {
                width: 1.5,
                color: if self.is_focused {
                    tokens.border_focus
                } else {
                    Color::rgba(0, 0, 0, 0)
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

pub(super) struct CalendarPopupParams<'a> {
    pub cur_selected: SimpleDate,
    pub view: SimpleDate,
    pub focus: SimpleDate,
    pub selected: Signal<SimpleDate>,
    pub view_month: Signal<SimpleDate>,
    pub focused_day: Signal<SimpleDate>,
    pub open: Signal<bool>,
    pub on_change: Option<DateCallback>,
    pub semantic_key: Option<&'a SemanticKey>,
}

pub(super) fn build_calendar_popup(params: CalendarPopupParams<'_>) -> WidgetNode {
    let tokens = current_theme_tokens();
    let month_title = format!(
        "{} {}",
        SimpleDate::month_name(params.view.month),
        params.view.year
    );

    let prev_key = params
        .semantic_key
        .and_then(|k| SemanticKey::new(format!("{}/prev-month", k.as_str())).ok());
    let next_key = params
        .semantic_key
        .and_then(|k| SemanticKey::new(format!("{}/next-month", k.as_str())).ok());

    let header = WidgetNode::container(vec![
        WidgetNode::keyed_component(
            "cal-prev",
            MonthNavButton {
                symbol: "<",
                next_month: false,
                view_month: params.view_month,
                focused_day: params.focused_day,
                semantic_key: prev_key,
            },
        ),
        WidgetNode::text(month_title.clone()).with_style(Style {
            color: Some(tokens.text_title),
            font_size: Some(13.0),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        }),
        WidgetNode::keyed_component(
            "cal-next",
            MonthNavButton {
                symbol: ">",
                next_month: true,
                view_month: params.view_month,
                focused_day: params.focused_day,
                semantic_key: next_key,
            },
        ),
    ])
    .with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::SpaceBetween,
            cross_align: FlexAlign::Center,
            gap: 8.0,
        })),
        ..Style::default()
    });

    let mut grid_cells = Vec::with_capacity(49);
    for wd in WEEKDAYS {
        grid_cells.push(
            WidgetNode::container(vec![WidgetNode::text(wd).with_style(Style {
                color: Some(tokens.text_muted),
                font_size: Some(11.0),
                font_weight: Some(FontWeight::SemiBold),
                ..Style::empty()
            })])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Center,
                    cross_align: FlexAlign::Center,
                    gap: 0.0,
                })),
                width: Some(32.0),
                height: Some(20.0),
                ..Style::default()
            }),
        );
    }

    let first = SimpleDate::new(params.view.year, params.view.month, 1);
    for _ in 0..first.day_of_week() {
        grid_cells.push(WidgetNode::container(Vec::new()).with_style(Style {
            width: Some(32.0),
            height: Some(26.0),
            ..Style::default()
        }));
    }

    let total_days = SimpleDate::days_in_month(params.view.year, params.view.month);
    for day in 1..=total_days {
        let d = SimpleDate::new(params.view.year, params.view.month, day);
        grid_cells.push(WidgetNode::keyed_component(
            format!("cal-day-{}-{}-{day}", d.year, d.month),
            CalendarDayCell {
                date: d,
                is_selected: d == params.cur_selected,
                is_focused: d == params.focus,
                selected: params.selected,
                focused_day: params.focused_day,
                open: params.open,
                on_change: params.on_change.clone(),
            },
        ));
    }

    let grid = WidgetNode::container(grid_cells).with_style(Style {
        layout: Some(LayoutMode::Grid(GridLayout {
            columns: vec![GridTrack::Px(32.0); 7],
            rows: Vec::new(),
            column_gap: 2.0,
            row_gap: 2.0,
        })),
        ..Style::default()
    });

    let mut popup = WidgetNode::container(vec![header, grid]).with_style(Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            main_align: FlexAlign::Start,
            cross_align: FlexAlign::Stretch,
            gap: 8.0,
        })),
        padding: Some(Insets::all(10.0)),
        background_color: Some(tokens.surface_popup),
        border: Some(Border {
            width: 1.0,
            color: tokens.border_normal,
            style: BorderStyle::Solid,
        }),
        corner_radius: Some(8.0),
        box_shadow: Some(BoxShadow {
            offset_x: 0.0,
            offset_y: 6.0,
            blur_radius: 18.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 120),
        }),
        ..Style::default()
    });

    if let Some(base) = params.semantic_key
        && let Ok(dlg_key) = SemanticKey::new(format!("{}/calendar", base.as_str()))
    {
        popup = popup.semantics(
            WidgetSemantics::new(dlg_key, SemanticRole::Dialog)
                .with_label(month_title)
                .with_state(SemanticState {
                    expanded: Some(true),
                    ..SemanticState::default()
                }),
        );
    }
    popup
}
