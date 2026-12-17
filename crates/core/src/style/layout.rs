#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    Row,
    #[default]
    Column,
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

/// Single track sizing entry for [`GridLayout`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridTrack {
    Auto,
    Px(f32),
    Fr(f32),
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
}
