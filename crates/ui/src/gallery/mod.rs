//! Official interactive component gallery (`GalleryApp`, `GalleryState`, ADR-0038 §3).
//!
//! Serves both as an interactive live showcase and as the unified rendering source for cross-backend
//! visual golden and WCAG 2.2 AA zero-violation gates.

mod pages;
mod state;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::semantic::SemanticKey;
use ironside_core::viewport::ViewportClass;
use ironside_widget::ergonomics::comp;
use ironside_widget::{
    AdaptiveDestination, AdaptiveScaffold, AdaptiveSheet, Button, StyledNode, col,
    current_theme_tokens, row, set_accessibility_preferences, set_theme_mode,
    set_viewport_environment, text,
};

pub use state::{GallerySection, GalleryState};

/// Top-level interactive component gallery component with live property toggles.
#[derive(Clone)]
pub struct GalleryApp {
    pub state: GalleryState,
}

impl Default for GalleryApp {
    fn default() -> Self {
        Self::new()
    }
}

impl GalleryApp {
    pub fn new() -> Self {
        let app = Self {
            state: GalleryState::new(),
        };
        app.sync_globals();
        app
    }

    pub fn with_state(state: GalleryState) -> Self {
        let app = Self { state };
        app.sync_globals();
        app
    }

    /// Synchronizes global reactive theme, accessibility, and viewport signals to match `self.state`.
    pub fn sync_globals(&self) {
        set_theme_mode(self.state.theme_mode());
        set_accessibility_preferences(self.state.accessibility_preferences());
        set_viewport_environment(self.state.viewport_environment());
    }

    fn build_toolbar(&self) -> WidgetNode {
        let st_theme = self.state.clone();
        let dark_btn = comp(
            Button::new(if self.state.dark_mode.get() {
                "Theme: Dark"
            } else {
                "Theme: Light"
            })
            .semantic_key(SemanticKey::new("gallery/toggle_theme").unwrap())
            .on_click(move || {
                st_theme.dark_mode.update(|v| *v = !*v);
                set_theme_mode(st_theme.theme_mode());
            }),
        );
        let rtl_btn = comp(
            Button::new(if self.state.rtl_mode.get() {
                "Dir: RTL"
            } else {
                "Dir: LTR"
            })
            .semantic_key(SemanticKey::new("gallery/toggle_rtl").unwrap())
            .on_click(self.state.rtl_mode.toggler()),
        );
        let st_scale = self.state.clone();
        let scale_btn = comp(
            Button::new(format!("Scale: {:.1}x", self.state.font_scale.get()))
                .semantic_key(SemanticKey::new("gallery/cycle_scale").unwrap())
                .on_click(move || {
                    st_scale.font_scale.update(|s| {
                        *s = if *s < 1.2 {
                            1.5
                        } else if *s < 1.8 {
                            2.0
                        } else {
                            1.0
                        };
                    });
                    set_accessibility_preferences(st_scale.accessibility_preferences());
                }),
        );
        let st_hc = self.state.clone();
        let hc_btn = comp(
            Button::new(if self.state.high_contrast.get() {
                "Contrast: High"
            } else {
                "Contrast: Standard"
            })
            .semantic_key(SemanticKey::new("gallery/toggle_hc").unwrap())
            .on_click(move || {
                st_hc.high_contrast.update(|v| *v = !*v);
                set_accessibility_preferences(st_hc.accessibility_preferences());
            }),
        );
        let st_rm = self.state.clone();
        let rm_btn = comp(
            Button::new(if self.state.reduced_motion.get() {
                "Motion: Reduced"
            } else {
                "Motion: Full"
            })
            .semantic_key(SemanticKey::new("gallery/toggle_motion").unwrap())
            .on_click(move || {
                st_rm.reduced_motion.update(|v| *v = !*v);
                set_accessibility_preferences(st_rm.accessibility_preferences());
            }),
        );
        let st_vp = self.state.clone();
        let vp_btn = comp(
            Button::new(format!("Viewport: {:?}", self.state.simulated_class.get()))
                .semantic_key(SemanticKey::new("gallery/cycle_viewport").unwrap())
                .on_click(move || {
                    st_vp.simulated_class.update(|c| {
                        *c = match *c {
                            ViewportClass::Compact => ViewportClass::Medium,
                            ViewportClass::Medium => ViewportClass::Expanded,
                            ViewportClass::Expanded => ViewportClass::Large,
                            ViewportClass::Large => ViewportClass::Compact,
                        };
                    });
                    set_viewport_environment(st_vp.viewport_environment());
                }),
        );

        let st_insp = self.state.clone();
        let inspector_btn = comp(
            Button::new(if self.state.inspector_enabled.get() {
                "Inspector: On"
            } else {
                "Inspector"
            })
            .semantic_key(SemanticKey::new("gallery/toggle_inspector").unwrap())
            .on_click(move || {
                let next = !st_insp.inspector_enabled.get();
                st_insp.inspector_enabled.set(next);
                crate::inspector_overlay::request_inspector_overlay(next);
            }),
        );

        row([
            dark_btn,
            rtl_btn,
            scale_btn,
            hc_btn,
            rm_btn,
            vp_btn,
            inspector_btn,
        ])
        .items_center()
        .gap(8.0)
        .p(8.0)
        .panel()
    }
}

impl Component for GalleryApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Side-effect-free reactive subscription to global theme tokens & viewport state.
        let _ = current_theme_tokens();
        let env = self.state.viewport_environment();

        let destinations: Vec<AdaptiveDestination> = GallerySection::ALL
            .iter()
            .map(|s| AdaptiveDestination::new(s.id(), s.title(), &s.title()[..1]))
            .collect();

        let state_for_body = self.state.clone();
        let scaffold = comp(
            AdaptiveScaffold::new(
                destinations,
                self.state.active_section,
                move |section_id, ctx| {
                    let sec = GallerySection::from_id(section_id);
                    pages::build_section_page(sec, &state_for_body, ctx)
                },
            )
            .environment(env),
        )
        .grow(1.0);

        let sheet = comp(
            AdaptiveSheet::new("Gallery Inspector Sheet", self.state.sheet_open, |_| {
                text("AdaptiveSheet switches automatically between BottomSheet and ModalDialog.")
                    .body()
            })
            .environment(env),
        );

        col([self.build_toolbar(), scaffold, sheet])
            .surface()
            .direction(self.state.layout_direction())
            .p(12.0)
            .gap(10.0)
    }
}
