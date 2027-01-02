//! Cross-platform declarative navigation stack and [`RouterView`].

mod lazy;
mod pattern;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, Event, EventPropagation, Key, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode, Style,
};
use ironside_reactivity::{Scope, Signal};

use crate::controls::forms::basic::Button;
use crate::theme::current_theme_tokens;

pub use lazy::{
    LazyRoute, LazyRouteMetrics, LazyRouteMetricsHandle, LazyRouteRegistry, UnmountPolicy,
};
pub use pattern::{PatternSegment, RouteMatch, RoutePattern, RouteSpecificity, normalize_path};

use lazy::{LazyRoutePool, ResolvedRoute};

pub(super) type RouteRenderer =
    Rc<dyn Fn(&RouteEntry, &NavigationStack, &mut BuildContext) -> WidgetNode>;

/// Single route entry on a [`NavigationStack`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteEntry {
    pub path: String,
    pub title: String,
    pub params: BTreeMap<String, String>,
}

impl RouteEntry {
    pub fn new(path: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            title: title.into(),
            params: BTreeMap::new(),
        }
    }

    pub fn with_param(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.insert(key.into(), value.into());
        self
    }
}

/// Reactive cross-platform navigation stack supporting push, pop, replace, and deep-link reset.
#[derive(Clone)]
pub struct NavigationStack {
    entries: Signal<Vec<RouteEntry>>,
}

impl NavigationStack {
    pub fn new(initial: RouteEntry) -> Self {
        Self {
            entries: Signal::new(vec![initial]),
        }
    }

    pub fn push(&self, entry: RouteEntry) {
        let mut stack = self.entries.get();
        stack.push(entry);
        self.entries.set(stack);
    }

    /// Pops the top route if more than one route remains, returning the popped entry.
    pub fn pop(&self) -> Option<RouteEntry> {
        let mut stack = self.entries.get();
        if stack.len() <= 1 {
            return None;
        }
        let popped = stack.pop();
        self.entries.set(stack);
        popped
    }

    pub fn replace(&self, entry: RouteEntry) {
        let mut stack = self.entries.get();
        if let Some(last) = stack.last_mut() {
            *last = entry;
        } else {
            stack.push(entry);
        }
        self.entries.set(stack);
    }

    pub fn reset(&self, root: RouteEntry) {
        self.entries.set(vec![root]);
    }

    pub fn can_go_back(&self) -> bool {
        self.entries.get().len() > 1
    }

    pub fn depth(&self) -> usize {
        self.entries.get().len()
    }

    pub fn current(&self) -> RouteEntry {
        self.entries
            .get()
            .last()
            .cloned()
            .unwrap_or_else(|| RouteEntry::new("/", ""))
    }
}

enum RouterMode {
    Eager(RouteRenderer),
    Lazy(Rc<RefCell<LazyRoutePool>>),
}

/// Component rendering the active route of a [`NavigationStack`] with optional header bar,
/// Alt+Left back shortcut, and optional lazy route mounting with [`UnmountPolicy`].
pub struct RouterView {
    stack: NavigationStack,
    mode: RouterMode,
    show_header: bool,
}

impl RouterView {
    pub fn new(
        stack: NavigationStack,
        render_route: impl Fn(&RouteEntry, &NavigationStack, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        Self {
            stack,
            mode: RouterMode::Eager(Rc::new(render_route)),
            show_header: true,
        }
    }

    /// Creates a lazy [`RouterView`] whose routes are instantiated on demand only when visited,
    /// with per-route [`Scope`] lifecycle management (`DestroyOnPop` vs `KeepAlive`).
    pub fn lazy(stack: NavigationStack, routes: Vec<LazyRoute>) -> Self {
        Self {
            stack,
            mode: RouterMode::Lazy(Rc::new(RefCell::new(LazyRoutePool::new(routes)))),
            show_header: true,
        }
    }

    /// Creates an empty lazy [`RouterView`] intended for chained [`RouterView::lazy_route`] calls.
    pub fn lazy_empty(stack: NavigationStack) -> Self {
        Self::lazy(stack, Vec::new())
    }

    /// Creates a lazy [`RouterView`] backed by a pre-configured [`LazyRouteRegistry`].
    pub fn from_registry(stack: NavigationStack, registry: LazyRouteRegistry) -> Self {
        Self {
            stack,
            mode: RouterMode::Lazy(Rc::new(RefCell::new(registry.into_pool()))),
            show_header: true,
        }
    }

    /// Registers a single lazy route with explicit [`UnmountPolicy`] and lightweight factory.
    ///
    /// If called on an eager [`RouterView`], transitions the router to lazy mode while keeping
    /// the original eager renderer as fallback for unmatched paths.
    pub fn lazy_route<C: Component + 'static>(
        mut self,
        path: impl Into<String>,
        policy: UnmountPolicy,
        factory: impl Fn(&RouteEntry, &NavigationStack, &Scope) -> C + 'static,
    ) -> Self {
        let route = LazyRoute::with_policy(path, policy, factory);
        match &self.mode {
            RouterMode::Lazy(pool) => {
                pool.borrow_mut().register_route(route);
            }
            RouterMode::Eager(fallback) => {
                let pool = LazyRoutePool::with_fallback(vec![route], Some(Rc::clone(fallback)));
                self.mode = RouterMode::Lazy(Rc::new(RefCell::new(pool)));
            }
        }
        self
    }

    /// Sets an optional fallback renderer for unmatched paths in lazy mode.
    pub fn with_fallback(
        self,
        fallback: impl Fn(&RouteEntry, &NavigationStack, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        if let RouterMode::Lazy(pool) = &self.mode {
            pool.borrow_mut().set_fallback(Rc::new(fallback));
        }
        self
    }

    /// Explicitly evicts and disposes a mounted (including `KeepAlive`) lazy route by path.
    pub fn evict_route(&self, path: &str) -> bool {
        match &self.mode {
            RouterMode::Lazy(pool) => pool.borrow_mut().evict(path),
            RouterMode::Eager(_) => false,
        }
    }

    /// Disposes and clears all mounted lazy route instances (including `KeepAlive` routes).
    pub fn clear_mounted_routes(&self) {
        if let RouterMode::Lazy(pool) = &self.mode {
            pool.borrow_mut().clear_all();
        }
    }

    /// Returns the number of currently mounted lazy route instances (zero for eager mode).
    pub fn mounted_route_count(&self) -> usize {
        match &self.mode {
            RouterMode::Lazy(pool) => pool.borrow().mounted_len(),
            RouterMode::Eager(_) => 0,
        }
    }

    /// Returns a snapshot of lazy route mount/disposal counters (zeroed in eager mode).
    pub fn lazy_metrics(&self) -> LazyRouteMetrics {
        match &self.mode {
            RouterMode::Lazy(pool) => pool.borrow().metrics(),
            RouterMode::Eager(_) => LazyRouteMetrics::default(),
        }
    }

    /// Returns a non-owning handle to observe [`LazyRouteMetrics`] after mounting the router.
    pub fn metrics_handle(&self) -> LazyRouteMetricsHandle {
        match &self.mode {
            RouterMode::Lazy(pool) => LazyRouteMetricsHandle::from_pool(pool),
            RouterMode::Eager(_) => LazyRouteMetricsHandle::empty(),
        }
    }

    pub fn show_header(mut self, show: bool) -> Self {
        self.show_header = show;
        self
    }
}

impl Component for RouterView {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let nav_kb = self.stack.clone();
        ctx.on_event(move |event| {
            if let Event::Keyboard(k) = event
                && k.modifiers.alt
                && k.key == Key::ArrowLeft
                && nav_kb.pop().is_some()
            {
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let current = self.stack.current();
        let can_back = self.stack.can_go_back();
        let mut children = Vec::new();

        if self.show_header {
            let mut header_items = Vec::new();
            if can_back {
                let nav_btn = self.stack.clone();
                header_items.push(WidgetNode::component(Button::new("← Back").on_click(
                    move || {
                        let _ = nav_btn.pop();
                    },
                )));
            }
            header_items.push(WidgetNode::text(current.title.clone()).with_style(Style {
                color: Some(tokens.text_title),
                font_size: Some(15.0),
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            }));
            children.push(WidgetNode::container(header_items).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Center,
                    gap: 10.0,
                })),
                padding: Some(Insets::new(8.0, 12.0, 8.0, 12.0)),
                background_color: Some(tokens.surface_panel),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::default()
            }));
        }

        let active_body = match &self.mode {
            RouterMode::Eager(render_route) => render_route(&current, &self.stack, ctx),
            RouterMode::Lazy(pool) => {
                let resolved = pool.borrow_mut().resolve_active(&current, &self.stack);
                match resolved {
                    ResolvedRoute::Mounted(component) => component.build(ctx),
                    ResolvedRoute::Fallback(fb) => fb(&current, &self.stack, ctx),
                    ResolvedRoute::NotFound(path) => {
                        WidgetNode::text(format!("Route not found: {path}"))
                    }
                }
            }
        };
        children.push(active_body);
        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            ..Style::default()
        })
    }
}
