use crate::i18n::LocaleId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    Row,
    #[default]
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexAlign {
    #[default]
    Start,
    Center,
    End,
    Stretch,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    Baseline,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlexLayout {
    pub direction: FlexDirection,
    pub main_align: FlexAlign,
    pub cross_align: FlexAlign,
    pub gap: f32,
}

impl FlexLayout {
    pub fn row() -> Self {
        Self {
            direction: FlexDirection::Row,
            ..Self::default()
        }
    }

    pub fn column() -> Self {
        Self {
            direction: FlexDirection::Column,
            ..Self::default()
        }
    }

    pub fn row_reverse() -> Self {
        Self {
            direction: FlexDirection::RowReverse,
            ..Self::default()
        }
    }

    pub fn column_reverse() -> Self {
        Self {
            direction: FlexDirection::ColumnReverse,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StackAlign {
    #[default]
    TopStart,
    TopCenter,
    TopEnd,
    CenterStart,
    Center,
    CenterEnd,
    BottomStart,
    BottomCenter,
    BottomEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StackLayout {
    pub align: StackAlign,
}

impl StackLayout {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Upper bound of a [`GridTrack::MinMax`] sizing range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridTrackMax {
    Auto,
    Px(f32),
    Fr(f32),
}

/// Single track sizing entry for [`GridLayout`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridTrack {
    Auto,
    Px(f32),
    Fr(f32),
    /// CSS `minmax(min_px, max)` track sizing.
    MinMax {
        min_px: f32,
        max: GridTrackMax,
    },
    /// CSS `repeat(auto-fit, minmax(min_px, 1fr))` responsive track list.
    AutoFit {
        min_px: f32,
    },
    /// CSS `repeat(auto-fill, minmax(min_px, 1fr))` responsive track list.
    AutoFill {
        min_px: f32,
    },
}

/// CSS Grid-like layout container mapped directly onto Taffy 0.16 Grid.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GridLayout {
    pub columns: Vec<GridTrack>,
    pub rows: Vec<GridTrack>,
    pub column_gap: f32,
    pub row_gap: f32,
}

impl GridLayout {
    pub fn columns(columns: Vec<GridTrack>) -> Self {
        Self {
            columns,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayoutMode {
    Flex(FlexLayout),
    Stack(StackLayout),
    Grid(GridLayout),
}

impl Default for LayoutMode {
    fn default() -> Self {
        Self::Flex(FlexLayout::default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overflow {
    #[default]
    Visible,
    Clip,
    Scroll,
    Auto,
}

impl Overflow {
    pub const fn clips_children(self) -> bool {
        matches!(self, Self::Clip | Self::Scroll | Self::Auto)
    }

    pub const fn is_scrollable(self) -> bool {
        matches!(self, Self::Scroll | Self::Auto)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Position {
    #[default]
    Relative,
    Absolute,
    /// Native sticky positioning: participates in normal flow and clamps within its containing
    /// block relative to the nearest scrollable ancestor viewport.
    Sticky,
}

/// Per-side `margin: auto` flags complementing pixel [`Style::margin`](super::Style::margin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MarginAuto {
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
    pub left: bool,
}

impl MarginAuto {
    pub const fn new(top: bool, right: bool, bottom: bool, left: bool) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub const fn all() -> Self {
        Self {
            top: true,
            right: true,
            bottom: true,
            left: true,
        }
    }

    pub const fn horizontal() -> Self {
        Self {
            top: false,
            right: true,
            bottom: false,
            left: true,
        }
    }

    pub const fn vertical() -> Self {
        Self {
            top: true,
            right: false,
            bottom: true,
            left: false,
        }
    }
}

/// Inline layout direction for Flex, Grid, and Stack containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutDirection {
    #[default]
    Ltr,
    Rtl,
    /// Inherits the resolved layout direction from the nearest ancestor (defaulting to [`Self::Ltr`]).
    Inherit,
}

impl LayoutDirection {
    /// Derives layout direction from a BCP-47 [`LocaleId`] (`ar`, `he`, `fa`, `ur` -> `Rtl`).
    pub fn from_locale(locale: &LocaleId) -> Self {
        if locale.is_rtl() {
            Self::Rtl
        } else {
            Self::Ltr
        }
    }

    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }

    pub const fn is_ltr(self) -> bool {
        matches!(self, Self::Ltr)
    }

    pub const fn is_inherit(self) -> bool {
        matches!(self, Self::Inherit)
    }

    /// Resolves [`Self::Inherit`] against an ancestor's resolved direction (defaulting to [`Self::Ltr`]).
    pub const fn resolve(self, inherited: Self) -> Self {
        match self {
            Self::Ltr => Self::Ltr,
            Self::Rtl => Self::Rtl,
            Self::Inherit => match inherited {
                Self::Rtl => Self::Rtl,
                Self::Ltr | Self::Inherit => Self::Ltr,
            },
        }
    }
}
