//! Cross-platform structural layout and composition controls for desktop (macOS / Windows / Linux)
//! and mobile (iOS / Android / HarmonyOS).
//!
//! Includes [`Accordion`], [`SplitPane`], [`SelectableText`], [`LazyGrid`], [`BentoGrid`],
//! [`Carousel`], [`Sheet`], [`StickyHeaderList`], [`PagingFeed`], [`Form`], [`CardStack`], and
//! [`StretchyHeader`].

#[cfg(feature = "extra-templates")]
mod card_stack;
#[cfg(feature = "extra-templates")]
mod carousel;
#[cfg(feature = "extra-dock")]
pub mod dock;
mod form_section;
mod grid_bento;
mod paging_feed;
pub mod panels;
pub mod selectable_text;
mod sheet;
mod sticky_header;
mod stretchy_header;

#[cfg(feature = "extra-templates")]
pub use card_stack::{CardStack, card_stack_transform};
#[cfg(feature = "extra-templates")]
pub use carousel::Carousel;
#[cfg(feature = "extra-dock")]
pub use dock::{
    DockDropZone, DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, DockWorkspace,
    DockWorkspaceApp,
};
pub use form_section::{Form, FormRow, FormSection};
pub use grid_bento::LazyGrid;
#[cfg(feature = "extra-templates")]
pub use grid_bento::{BentoGrid, BentoItem};
pub use paging_feed::{PagingAxis, PagingFeed, next_page_after_drag};
pub use panels::{Accordion, AccordionSection, SplitDirection, SplitPane};
pub use selectable_text::{SelectableText, TextSelectionState};
pub use sheet::{Sheet, SheetDetent};
pub use sticky_header::{StickyHeaderList, StickySection, pinned_header};
pub use stretchy_header::StretchyHeader;

/// Horizontal swipe direction for card stacks and paging feeds.
#[cfg(not(feature = "extra-templates"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDirection {
    Left,
    Right,
}
#[cfg(feature = "extra-templates")]
pub use card_stack::SwipeDirection;

#[cfg(all(test, feature = "extra-templates", feature = "extra-dock"))]
mod tests;
