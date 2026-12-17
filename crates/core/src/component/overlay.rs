//! Declarative overlay specification, placement, anchor, and dismiss types (ADR-0017).

use crate::geometry::Point;
use crate::style::Color;

/// Preferred side of an anchor rectangle for overlay placement (ADR-0017 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementSide {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl PlacementSide {
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Cross-axis alignment relative to the anchor rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Configuration for anchored overlay placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub side: PlacementSide,
    pub align: PlacementAlign,
    pub offset: f32,
    pub flip: bool,
    pub shift: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            side: PlacementSide::Bottom,
            align: PlacementAlign::Start,
            offset: 0.0,
            flip: true,
            shift: true,
        }
    }
}

impl Placement {
    pub const fn new(side: PlacementSide, align: PlacementAlign) -> Self {
        Self {
            side,
            align,
            offset: 0.0,
            flip: true,
            shift: true,
        }
    }

    pub const fn with_offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    pub const fn with_flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    pub const fn with_shift(mut self, shift: bool) -> Self {
        self.shift = shift;
        self
    }
}

/// Anchor target for an overlay node (ADR-0017 §2).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum OverlayAnchor {
    /// Anchor to the parent widget's layout rectangle.
    #[default]
    Parent,
    /// Anchor to a specific point in viewport logical coordinates (e.g. context menu).
    Point(Point<f32>),
    /// Center or constrain relative to the entire viewport (e.g. modal dialog).
    Viewport,
}

/// Controls which user triggers emit [`crate::component::Event::Dismiss`] for an overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DismissPolicy {
    pub escape: bool,
    pub outside_pointer: bool,
}

impl Default for DismissPolicy {
    fn default() -> Self {
        Self::all()
    }
}

impl DismissPolicy {
    pub const fn all() -> Self {
        Self {
            escape: true,
            outside_pointer: true,
        }
    }

    pub const fn none() -> Self {
        Self {
            escape: false,
            outside_pointer: false,
        }
    }

    pub const fn escape_only() -> Self {
        Self {
            escape: true,
            outside_pointer: false,
        }
    }

    pub const fn outside_only() -> Self {
        Self {
            escape: false,
            outside_pointer: true,
        }
    }
}

/// Reason why an overlay dismiss request was triggered (ADR-0017 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismissReason {
    Escape,
    OutsidePointer,
}

/// Specification for a declarative [`crate::component::WidgetNode::Overlay`] (ADR-0017).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySpec {
    pub anchor: OverlayAnchor,
    pub placement: Placement,
    pub modal: bool,
    pub backdrop: Option<Color>,
    pub pass_through: bool,
    pub dismiss: DismissPolicy,
}

impl Default for OverlaySpec {
    fn default() -> Self {
        Self::popover()
    }
}

impl OverlaySpec {
    /// Modal dialog centered in the viewport with a dimmed backdrop and focus trap.
    pub fn modal() -> Self {
        Self {
            anchor: OverlayAnchor::Viewport,
            placement: Placement::default(),
            modal: true,
            backdrop: Some(Color::rgba(0, 0, 0, 128)),
            pass_through: false,
            dismiss: DismissPolicy::all(),
        }
    }

    /// Non-modal popover anchored to its parent widget.
    pub fn popover() -> Self {
        Self {
            anchor: OverlayAnchor::Parent,
            placement: Placement::new(PlacementSide::Bottom, PlacementAlign::Start)
                .with_offset(4.0),
            modal: false,
            backdrop: None,
            pass_through: false,
            dismiss: DismissPolicy::all(),
        }
    }

    /// Context menu anchored to a specific viewport point.
    pub fn menu(point: Point<f32>) -> Self {
        Self {
            anchor: OverlayAnchor::Point(point),
            placement: Placement::new(PlacementSide::Bottom, PlacementAlign::Start),
            modal: false,
            backdrop: None,
            pass_through: false,
            dismiss: DismissPolicy::all(),
        }
    }

    /// Non-interactive tooltip that passes pointer hit-tests through to underlying widgets.
    pub fn tooltip() -> Self {
        Self {
            anchor: OverlayAnchor::Parent,
            placement: Placement::new(PlacementSide::Top, PlacementAlign::Center).with_offset(6.0),
            modal: false,
            backdrop: None,
            pass_through: true,
            dismiss: DismissPolicy::none(),
        }
    }

    pub fn with_anchor(mut self, anchor: OverlayAnchor) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn with_placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    pub fn with_modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    pub fn with_backdrop(mut self, backdrop: Option<Color>) -> Self {
        self.backdrop = backdrop;
        self
    }

    pub fn with_pass_through(mut self, pass_through: bool) -> Self {
        self.pass_through = pass_through;
        self
    }

    pub fn with_dismiss(mut self, dismiss: DismissPolicy) -> Self {
        self.dismiss = dismiss;
        self
    }
}
