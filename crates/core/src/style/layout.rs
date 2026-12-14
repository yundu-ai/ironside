/// Main axis direction for a Flex container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    Row,
    #[default]
    Column,
}

/// Alignment along the main or cross axis of a Flex container.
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

/// Configuration for Flex container layout.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlexLayout {
    pub direction: FlexDirection,
    pub main_align: FlexAlign,
    pub cross_align: FlexAlign,
    pub gap: f32,
}

impl FlexLayout {
    /// Creates a horizontal (`Row`) Flex layout with default alignment and zero gap.
    pub fn row() -> Self {
        Self {
            direction: FlexDirection::Row,
            ..Self::default()
        }
    }

    /// Creates a vertical (`Column`) Flex layout with default alignment and zero gap.
    pub fn column() -> Self {
        Self {
            direction: FlexDirection::Column,
            ..Self::default()
        }
    }
}

/// 9-point alignment for children inside a Stack container.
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

/// Configuration for layered Stack container layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StackLayout {
    pub align: StackAlign,
}

impl StackLayout {
    /// Creates a Stack layout with default (`TopStart`) alignment.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Container layout mode.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutMode {
    Flex(FlexLayout),
    Stack(StackLayout),
}

impl Default for LayoutMode {
    fn default() -> Self {
        Self::Flex(FlexLayout::default())
    }
}

/// Overflow handling behavior for container bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overflow {
    #[default]
    Visible,
    Clip,
}
