//! Lazy route definitions, registry, scope-backed pool, and observability metrics (ADR-0043 §3.1).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_reactivity::Scope;

use super::pattern::{RouteMatch, RoutePattern, normalize_path};
use super::{NavigationStack, RouteEntry, RouteRenderer};

type LazyRouteFactory = Rc<dyn Fn(&RouteEntry, &NavigationStack, &Scope) -> Box<dyn Component>>;

/// Lifecycle policy controlling what happens to a [`LazyRoute`]'s reactive [`Scope`] and
/// component instance when navigation leaves the route (ADR-0043 §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnmountPolicy {
    /// Immediately disposes the route's [`Scope`] (running `on_cleanup` hooks and freeing scoped
    /// signals/memos/effects) and drops its component instance as soon as the route becomes
    /// inactive.
    #[default]
    DestroyOnPop,
    /// Retains the route's [`Scope`] and component instance across route switches so form drafts,
    /// scroll positions, and reactive state survive without re-running the factory.
    KeepAlive,
}

/// Snapshot of lazy route instantiation and disposal counters for `TestHarness` and DevTools.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LazyRouteMetrics {
    pub registered_routes: usize,
    pub mounted_routes: usize,
    pub mount_count: u64,
    pub dispose_count: u64,
}

/// Non-owning handle for inspecting live [`LazyRouteMetrics`] after a [`RouterView`](super::RouterView)
/// has been moved into a runtime or test harness.
#[derive(Clone, Default)]
pub struct LazyRouteMetricsHandle {
    pool: Option<Weak<RefCell<LazyRoutePool>>>,
}

impl LazyRouteMetricsHandle {
    pub(super) fn from_pool(pool: &Rc<RefCell<LazyRoutePool>>) -> Self {
        Self {
            pool: Some(Rc::downgrade(pool)),
        }
    }

    pub(super) fn empty() -> Self {
        Self { pool: None }
    }

    /// Returns the latest [`LazyRouteMetrics`] snapshot, or zeroed defaults if the router is eager
    /// or has already been dropped.
    pub fn snapshot(&self) -> LazyRouteMetrics {
        self.pool
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|pool| pool.borrow().metrics())
            .unwrap_or_default()
    }
}

/// Declarative lazy route definition registered on [`RouterView::lazy`](super::RouterView::lazy)
/// or [`LazyRouteRegistry`].
///
/// The factory closure is never invoked until the route is first visited.
#[derive(Clone)]
pub struct LazyRoute {
    pub path: String,
    pub unmount_policy: UnmountPolicy,
    pattern: RoutePattern,
    factory: LazyRouteFactory,
}

impl LazyRoute {
    /// Registers a lazy route for `path` with the default [`UnmountPolicy::DestroyOnPop`].
    pub fn new<C: Component + 'static>(
        path: impl Into<String>,
        factory: impl Fn(&RouteEntry, &NavigationStack, &Scope) -> C + 'static,
    ) -> Self {
        Self::with_policy(path, UnmountPolicy::DestroyOnPop, factory)
    }

    /// Registers a lazy route for `path` with an explicit [`UnmountPolicy`].
    pub fn with_policy<C: Component + 'static>(
        path: impl Into<String>,
        policy: UnmountPolicy,
        factory: impl Fn(&RouteEntry, &NavigationStack, &Scope) -> C + 'static,
    ) -> Self {
        let path = path.into();
        let pattern = RoutePattern::new(path.clone());
        Self {
            path,
            unmount_policy: policy,
            pattern,
            factory: Rc::new(move |entry, nav, scope| Box::new(factory(entry, nav, scope))),
        }
    }

    /// Returns the compiled URLPattern-style [`RoutePattern`] for this route.
    pub fn pattern(&self) -> &RoutePattern {
        &self.pattern
    }

    pub fn with_unmount_policy(mut self, policy: UnmountPolicy) -> Self {
        self.unmount_policy = policy;
        self
    }

    pub fn keep_alive(mut self) -> Self {
        self.unmount_policy = UnmountPolicy::KeepAlive;
        self
    }

    pub fn destroy_on_pop(mut self) -> Self {
        self.unmount_policy = UnmountPolicy::DestroyOnPop;
        self
    }
}

/// Builder-style registry for assembling lazy route tables without instantiating any page state.
#[derive(Clone, Default)]
pub struct LazyRouteRegistry {
    routes: Vec<LazyRoute>,
    fallback: Option<RouteRenderer>,
}

impl LazyRouteRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers (or replaces by path) a [`LazyRoute`] definition.
    pub fn register(mut self, route: LazyRoute) -> Self {
        self.add(route);
        self
    }

    /// Mutably registers (or replaces by normalized pattern) a [`LazyRoute`] definition.
    pub fn add(&mut self, route: LazyRoute) {
        if let Some(existing) = self
            .routes
            .iter_mut()
            .find(|r| r.pattern.normalized() == route.pattern.normalized())
        {
            *existing = route;
        } else {
            self.routes.push(route);
        }
    }

    /// Shorthand for registering a route with explicit `policy` and lightweight `factory`.
    pub fn route<C: Component + 'static>(
        self,
        path: impl Into<String>,
        policy: UnmountPolicy,
        factory: impl Fn(&RouteEntry, &NavigationStack, &Scope) -> C + 'static,
    ) -> Self {
        self.register(LazyRoute::with_policy(path, policy, factory))
    }

    /// Sets an optional fallback renderer for unmatched paths.
    pub fn with_fallback(
        mut self,
        fallback: impl Fn(&RouteEntry, &NavigationStack, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        self.fallback = Some(Rc::new(fallback));
        self
    }

    pub fn len(&self) -> usize {
        self.routes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    pub fn contains_path(&self, path: &str) -> bool {
        let normalized = normalize_path(path);
        self.routes
            .iter()
            .any(|r| r.path == path || r.pattern.normalized() == normalized)
    }

    /// Resolves the highest-specificity matching route and extracted parameters for `path`.
    pub fn match_path(&self, path: &str) -> Option<(&LazyRoute, RouteMatch)> {
        find_best_route_match(&self.routes, path)
    }

    pub fn into_routes(self) -> Vec<LazyRoute> {
        self.routes
    }

    pub(super) fn into_pool(self) -> LazyRoutePool {
        LazyRoutePool::with_fallback(self.routes, self.fallback)
    }
}

struct MountedLazyRoute {
    scope: Scope,
    unmount_policy: UnmountPolicy,
    component: Rc<dyn Component>,
}

pub(super) enum ResolvedRoute {
    Mounted(Rc<dyn Component>),
    Fallback(RouteRenderer),
    NotFound(String),
}

pub(super) struct LazyRoutePool {
    routes: Vec<LazyRoute>,
    mounted: HashMap<String, MountedLazyRoute>,
    active_path: Option<String>,
    fallback: Option<RouteRenderer>,
    mount_count: u64,
    dispose_count: u64,
}

impl LazyRoutePool {
    pub(super) fn new(routes: Vec<LazyRoute>) -> Self {
        Self::with_fallback(routes, None)
    }

    pub(super) fn with_fallback(routes: Vec<LazyRoute>, fallback: Option<RouteRenderer>) -> Self {
        let mut deduped = Vec::with_capacity(routes.len());
        for route in routes {
            if let Some(existing) = deduped
                .iter_mut()
                .find(|r: &&mut LazyRoute| r.pattern.normalized() == route.pattern.normalized())
            {
                *existing = route;
            } else {
                deduped.push(route);
            }
        }
        Self {
            routes: deduped,
            mounted: HashMap::new(),
            active_path: None,
            fallback,
            mount_count: 0,
            dispose_count: 0,
        }
    }

    pub(super) fn register_route(&mut self, route: LazyRoute) {
        if let Some(existing) = self
            .routes
            .iter_mut()
            .find(|r| r.pattern.normalized() == route.pattern.normalized())
        {
            *existing = route;
        } else {
            self.routes.push(route);
        }
    }

    pub(super) fn set_fallback(&mut self, fallback: RouteRenderer) {
        self.fallback = Some(fallback);
    }

    /// Resolves the active route, disposing any previous `DestroyOnPop` route and instantiating
    /// the target route inside its own [`Scope`] on first visit.
    ///
    /// Returns a [`ResolvedRoute`] so callers drop the `RefCell` borrow before invoking `build`.
    pub(super) fn resolve_active(
        &mut self,
        entry: &RouteEntry,
        stack: &NavigationStack,
    ) -> ResolvedRoute {
        let normalized_path = normalize_path(&entry.path);
        if let Some(prev) = self.active_path.as_deref()
            && prev != normalized_path
        {
            let should_destroy = self
                .mounted
                .get(prev)
                .is_some_and(|m| m.unmount_policy == UnmountPolicy::DestroyOnPop);
            if should_destroy && let Some(removed) = self.mounted.remove(prev) {
                drop(removed.component);
                removed.scope.dispose();
                self.dispose_count += 1;
            }
        }
        self.active_path = Some(normalized_path.clone());

        if !self.mounted.contains_key(&normalized_path)
            && let Some((def, matched)) = find_best_route_match(&self.routes, &entry.path)
        {
            let resolved_entry = matched.merge_into_entry(entry);
            let scope = Scope::new();
            let factory = Rc::clone(&def.factory);
            let policy = def.unmount_policy;
            let boxed = scope.run(|| factory(&resolved_entry, stack, &scope));
            self.mounted.insert(
                normalized_path.clone(),
                MountedLazyRoute {
                    scope,
                    unmount_policy: policy,
                    component: Rc::from(boxed),
                },
            );
            self.mount_count += 1;
        }

        if let Some(mounted) = self.mounted.get(&normalized_path) {
            ResolvedRoute::Mounted(Rc::clone(&mounted.component))
        } else if let Some(fb) = &self.fallback {
            ResolvedRoute::Fallback(Rc::clone(fb))
        } else {
            ResolvedRoute::NotFound(entry.path.clone())
        }
    }

    pub(super) fn evict(&mut self, path: &str) -> bool {
        let key = normalize_path(path);
        if let Some(removed) = self.mounted.remove(&key) {
            drop(removed.component);
            removed.scope.dispose();
            self.dispose_count += 1;
            if self.active_path.as_deref() == Some(key.as_str()) {
                self.active_path = None;
            }
            true
        } else {
            false
        }
    }

    pub(super) fn clear_all(&mut self) {
        for (_, mounted) in self.mounted.drain() {
            drop(mounted.component);
            mounted.scope.dispose();
            self.dispose_count += 1;
        }
        self.active_path = None;
    }

    pub(super) fn mounted_len(&self) -> usize {
        self.mounted.len()
    }

    pub(super) fn metrics(&self) -> LazyRouteMetrics {
        LazyRouteMetrics {
            registered_routes: self.routes.len(),
            mounted_routes: self.mounted.len(),
            mount_count: self.mount_count,
            dispose_count: self.dispose_count,
        }
    }
}

fn find_best_route_match<'a>(
    routes: &'a [LazyRoute],
    path: &str,
) -> Option<(&'a LazyRoute, RouteMatch)> {
    let mut best: Option<(&'a LazyRoute, RouteMatch)> = None;
    for route in routes {
        if let Some(matched) = route.pattern.matches(path) {
            let is_better = best
                .as_ref()
                .is_none_or(|(_, current)| matched.specificity > current.specificity);
            if is_better {
                best = Some((route, matched));
            }
        }
    }
    best
}
