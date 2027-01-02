//! Adaptive multi-form-factor navigation (`AdaptiveScaffold`) and presentation (`AdaptiveSheet`)
//! reacting to [`ViewportClass`] and [`InputModality`] (ADR-0039 §1).

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode, WidgetSemantics};
use ironside_core::geometry::{LogicalInsets, Size};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{CursorShape, FlexAlign, FlexLayout, LayoutMode, Style};
use ironside_core::viewport::{InputModality, ViewportClass, ViewportEnvironment};
use ironside_reactivity::Signal;

use crate::ergonomics::{Interactive, StyledNode, col, row, spacer, text};
use crate::theme::current_theme_tokens;

thread_local! {
    static VIEWPORT_ENV_SIGNAL: RefCell<Signal<ViewportEnvironment>> =
        RefCell::new(Signal::new_unscoped(ViewportEnvironment::default()));
}

/// Returns the thread-local reactive [`ViewportEnvironment`] signal.
pub fn viewport_environment_signal() -> Signal<ViewportEnvironment> {
    VIEWPORT_ENV_SIGNAL.with(|cell| *cell.borrow())
}

/// Updates the active reactive [`ViewportEnvironment`] (rebuilding subscribed adaptive controls).
pub fn set_viewport_environment(env: ViewportEnvironment) {
    let sig = viewport_environment_signal();
    if sig.get_untracked() != env {
        sig.set(env);
    }
}

/// Convenience helper updating viewport size and input modality together.
pub fn set_viewport_size_and_modality(size: Size<f32>, modality: InputModality) {
    set_viewport_environment(ViewportEnvironment::from_size(size, modality));
}

/// Reads the active [`ViewportEnvironment`], subscribing the active component build.
pub fn current_viewport_environment() -> ViewportEnvironment {
    viewport_environment_signal().get()
}

/// Single destination item declared once for [`AdaptiveScaffold`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptiveDestination {
    pub id: String,
    pub label: String,
    pub short_icon: String,
}

impl AdaptiveDestination {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        short_icon: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            short_icon: short_icon.into(),
        }
    }
}

/// Resolved navigation chrome selected by [`AdaptiveScaffold`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdaptiveNavForm {
    BottomBar,
    NavigationRail,
    Sidebar,
}

impl AdaptiveNavForm {
    pub const fn for_viewport(class: ViewportClass) -> Self {
        match class {
            ViewportClass::Compact => Self::BottomBar,
            ViewportClass::Medium => Self::NavigationRail,
            ViewportClass::Expanded | ViewportClass::Large => Self::Sidebar,
        }
    }
}

type BodyBuilder = Rc<dyn Fn(&str, &mut BuildContext) -> WidgetNode>;
type AuxBuilder = Rc<dyn Fn(&str, &mut BuildContext) -> WidgetNode>;

/// Single declarative scaffold adapting automatically across phone (`BottomBar`), tablet
/// (`NavigationRail`), and desktop (`Sidebar` + optional detail/auxiliary pane).
pub struct AdaptiveScaffold {
    destinations: Vec<AdaptiveDestination>,
    active_id: Signal<String>,
    env_override: Option<ViewportEnvironment>,
    body: BodyBuilder,
    auxiliary: Option<AuxBuilder>,
}

impl AdaptiveScaffold {
    pub fn new(
        destinations: Vec<AdaptiveDestination>,
        active_id: Signal<String>,
        body: impl Fn(&str, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            destinations,
            active_id,
            env_override: None,
            body: Rc::new(body),
            auxiliary: None,
        }
    }

    /// Overrides the reactive thread-local [`ViewportEnvironment`] (useful in previews/tests).
    pub fn environment(mut self, env: ViewportEnvironment) -> Self {
        self.env_override = Some(env);
        self
    }

    /// Attaches an optional secondary/detail pane shown alongside main content on `Expanded`/`Large`.
    pub fn auxiliary_pane(
        mut self,
        pane: impl Fn(&str, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        self.auxiliary = Some(Rc::new(pane));
        self
    }

    fn build_nav_item(
        &self,
        dest: &AdaptiveDestination,
        selected: bool,
        form: AdaptiveNavForm,
        min_target: f32,
    ) -> WidgetNode {
        let tokens = current_theme_tokens();
        let active = self.active_id;
        let target_id = dest.id.clone();
        let caption = match form {
            AdaptiveNavForm::NavigationRail => dest.short_icon.clone(),
            AdaptiveNavForm::BottomBar | AdaptiveNavForm::Sidebar => {
                format!("{} {}", dest.short_icon, dest.label)
            }
        };
        let bg = if selected {
            tokens.accent_primary
        } else {
            tokens.surface_control
        };
        let fg = if selected {
            tokens.text_on_accent
        } else {
            tokens.text_primary
        };

        let btn = WidgetNode::container(vec![text(caption).text_color(fg).font_size(13.0)])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    main_align: FlexAlign::Center,
                    cross_align: FlexAlign::Center,
                    ..FlexLayout::row()
                })),
                min_width: Some(min_target),
                min_height: Some(min_target),
                padding_logical: Some(LogicalInsets::new(
                    Some(6.0),
                    Some(10.0),
                    Some(6.0),
                    Some(10.0),
                )),
                background_color: Some(bg),
                corner_radius: Some(8.0),
                cursor: Some(CursorShape::Pointer),
                ..Style::default()
            })
            .semantics(
                WidgetSemantics::new(
                    SemanticKey::new(format!("adaptive/nav/{}", dest.id))
                        .unwrap_or_else(|_| SemanticKey::new("adaptive/nav/item").unwrap()),
                    SemanticRole::Tab,
                )
                .with_label(dest.label.clone()),
            );

        Interactive::new(btn)
            .focusable(true)
            .on_click(move || active.set(target_id.clone()))
            .into_node()
    }
}

impl Component for AdaptiveScaffold {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let env = self
            .env_override
            .unwrap_or_else(current_viewport_environment);
        let tokens = current_theme_tokens();
        let active = self.active_id.get();
        let form = AdaptiveNavForm::for_viewport(env.viewport_class);
        let min_target = env.min_interactive_target_lp();

        let nav_items: Vec<WidgetNode> = self
            .destinations
            .iter()
            .map(|d| self.build_nav_item(d, d.id == active, form, min_target))
            .collect();

        let main_pane = (self.body)(&active, ctx).grow(1.0);
        let content_area = if env.viewport_class.shows_sidebar()
            && let Some(aux) = &self.auxiliary
        {
            let detail = aux(&active, ctx).w(280.0);
            row([main_pane, detail]).gap(12.0).grow(1.0)
        } else {
            main_pane
        };

        match form {
            AdaptiveNavForm::BottomBar => {
                let bar = row(nav_items)
                    .justify_between()
                    .items_center()
                    .gap(6.0)
                    .p(8.0)
                    .bg(tokens.surface_panel)
                    .semantics(
                        WidgetSemantics::new(
                            SemanticKey::new("adaptive/bottom_bar").unwrap(),
                            SemanticRole::Nav,
                        )
                        .with_label("Bottom Navigation"),
                    );
                col([content_area, bar]).surface().grow(1.0)
            }
            AdaptiveNavForm::NavigationRail => {
                let rail = col(nav_items)
                    .gap(8.0)
                    .p(8.0)
                    .w(76.0)
                    .bg(tokens.surface_panel)
                    .semantics(
                        WidgetSemantics::new(
                            SemanticKey::new("adaptive/nav_rail").unwrap(),
                            SemanticRole::Nav,
                        )
                        .with_label("Navigation Rail"),
                    );
                row([rail, content_area]).surface().grow(1.0)
            }
            AdaptiveNavForm::Sidebar => {
                let sidebar = col(nav_items)
                    .gap(6.0)
                    .p(12.0)
                    .w(220.0)
                    .bg(tokens.surface_panel)
                    .semantics(
                        WidgetSemantics::new(
                            SemanticKey::new("adaptive/sidebar").unwrap(),
                            SemanticRole::Nav,
                        )
                        .with_label("Sidebar Navigation"),
                    );
                row([sidebar, content_area]).surface().grow(1.0)
            }
        }
    }
}

/// Resolved presentation mode for [`AdaptiveSheet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdaptiveSheetMode {
    BottomSheet,
    ModalDialog,
}

impl AdaptiveSheetMode {
    pub const fn for_environment(env: ViewportEnvironment) -> Self {
        if env.viewport_class.is_compact() || env.input_modality.is_touch() {
            Self::BottomSheet
        } else {
            Self::ModalDialog
        }
    }
}

/// Single declarative modal/sheet presenting as a swipe/tap-dismissible bottom sheet on compact/touch
/// devices and a centered dialog on medium/desktop screens.
pub struct AdaptiveSheet {
    title: String,
    open: Signal<bool>,
    env_override: Option<ViewportEnvironment>,
    content: Rc<dyn Fn(&mut BuildContext) -> WidgetNode>,
}

impl AdaptiveSheet {
    pub fn new(
        title: impl Into<String>,
        open: Signal<bool>,
        content: impl Fn(&mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            open,
            env_override: None,
            content: Rc::new(content),
        }
    }

    pub fn environment(mut self, env: ViewportEnvironment) -> Self {
        self.env_override = Some(env);
        self
    }
}

impl Component for AdaptiveSheet {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if !self.open.get() {
            return WidgetNode::empty();
        }
        let env = self
            .env_override
            .unwrap_or_else(current_viewport_environment);
        let tokens = current_theme_tokens();
        let mode = AdaptiveSheetMode::for_environment(env);
        let min_target = env.min_interactive_target_lp();
        let open_sig = self.open;

        let close_btn = Interactive::new(
            WidgetNode::container(vec![text("Close").text_color(tokens.text_primary)])
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        main_align: FlexAlign::Center,
                        cross_align: FlexAlign::Center,
                        ..FlexLayout::row()
                    })),
                    min_width: Some(min_target),
                    min_height: Some(min_target),
                    padding_logical: Some(LogicalInsets::new(
                        Some(6.0),
                        Some(10.0),
                        Some(6.0),
                        Some(10.0),
                    )),
                    background_color: Some(tokens.surface_control),
                    corner_radius: Some(8.0),
                    cursor: Some(CursorShape::Pointer),
                    ..Style::default()
                })
                .semantics(
                    WidgetSemantics::new(
                        SemanticKey::new("adaptive/sheet/close").unwrap(),
                        SemanticRole::Button,
                    )
                    .with_label("Close"),
                ),
        )
        .focusable(true)
        .on_click(move || open_sig.set(false))
        .into_node();

        let header = row([text(self.title.clone()).title_md(), spacer(), close_btn])
            .items_center()
            .gap(8.0);
        let body = (self.content)(ctx);

        let (key, sheet_box) = match mode {
            AdaptiveSheetMode::BottomSheet => {
                let handle = WidgetNode::container(Vec::new())
                    .w(40.0)
                    .h(4.0)
                    .bg(tokens.border_normal)
                    .rounded(2.0);
                let panel = col([handle, header, body])
                    .gap(10.0)
                    .p(16.0)
                    .bg(tokens.surface_popup)
                    .rounded(16.0)
                    .border(1.0, tokens.border_normal);
                ("adaptive/bottom_sheet", panel)
            }
            AdaptiveSheetMode::ModalDialog => {
                let dialog = col([header, body])
                    .gap(12.0)
                    .p(20.0)
                    .w(440.0)
                    .bg(tokens.surface_popup)
                    .rounded(12.0)
                    .border(1.0, tokens.border_normal);
                ("adaptive/modal_dialog", dialog)
            }
        };

        let container = sheet_box.semantics(
            WidgetSemantics::new(SemanticKey::new(key).unwrap(), SemanticRole::Dialog)
                .with_label(self.title.clone()),
        );
        WidgetNode::overlay(OverlaySpec::modal(), container)
    }
}
