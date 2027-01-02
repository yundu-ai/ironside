//! Focus changes, RTL-aware horizontal arrow navigation, and the caret-blink restarts they drive.

use ironside_core::component::{Event, FocusEvent, Key, KeyboardEvent, Modifiers};
use ironside_core::style::LayoutDirection;
use ironside_core::types::{Error, WidgetId};
use ironside_core::widget::WidgetTree;

use crate::layout::LayoutTree;

use super::RuntimeDirtyFlags;

impl super::Runtime {
    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.focused_widget
    }

    /// Returns `true` when `id` or any of its ancestors is marked `inert`.
    pub fn is_inert(&self, id: WidgetId) -> bool {
        let Some(tree) = self.widget_tree() else {
            return false;
        };
        let mut current = Some(id);
        let mut steps = tree.len().saturating_add(1);
        while let Some(cur) = current {
            if steps == 0 {
                break;
            }
            steps -= 1;
            if self.mounted.get(&cur).is_some_and(|entry| entry.inert) {
                return true;
            }
            current = tree.get(cur).and_then(|w| w.parent());
        }
        false
    }

    /// Returns `true` when `id` is equal to `ancestor` or lies within `ancestor`'s subtree.
    pub(super) fn is_descendant_of(&self, id: WidgetId, ancestor: WidgetId) -> bool {
        let Some(tree) = self.widget_tree() else {
            return false;
        };
        let mut current = Some(id);
        let mut steps = tree.len().saturating_add(1);
        while let Some(cur) = current {
            if cur == ancestor {
                return true;
            }
            if steps == 0 {
                break;
            }
            steps -= 1;
            current = tree.get(cur).and_then(|w| w.parent());
        }
        false
    }

    /// Returns `true` when `id` can receive programmatic or pointer focus (HTML §6.6:
    /// `focusable == true` or any explicit `tab_index`, and neither disabled nor inert).
    pub fn is_focusable(&self, id: WidgetId) -> bool {
        !self.is_disabled(id)
            && !self.is_inert(id)
            && self
                .mounted
                .get(&id)
                .is_some_and(|entry| entry.focusable || entry.tab_index.is_some())
    }

    /// Walks upward from `id` (inclusive) to the root and returns the nearest focusable `WidgetId`.
    pub fn nearest_focusable(&self, id: WidgetId) -> Option<WidgetId> {
        let tree = self.widget_tree()?;
        let mut current = Some(id);
        while let Some(cur) = current {
            let widget = tree.get(cur)?;
            if self.is_focusable(cur) {
                return Some(cur);
            }
            current = widget.parent();
        }
        None
    }

    /// Advances focus to the next focusable widget in pre-order traversal, wrapping from last to first.
    pub fn focus_next(&mut self) -> Option<WidgetId> {
        self.cycle_focus(true)
    }

    /// Moves focus to the previous focusable widget in pre-order traversal, wrapping from first to last.
    pub fn focus_prev(&mut self) -> Option<WidgetId> {
        self.cycle_focus(false)
    }

    /// Advances focus to the next focusable widget in pre-order traversal and scrolls it into view.
    pub fn focus_next_with_layout(&mut self, layout: &LayoutTree) -> Option<WidgetId> {
        let next = self.cycle_focus(true);
        if let Some(id) = next {
            self.scroll_into_view(layout, id);
        }
        next
    }

    /// Moves focus to the previous focusable widget in pre-order traversal and scrolls it into view.
    pub fn focus_prev_with_layout(&mut self, layout: &LayoutTree) -> Option<WidgetId> {
        let next = self.cycle_focus(false);
        if let Some(id) = next {
            self.scroll_into_view(layout, id);
        }
        next
    }

    /// Resolves the effective [`LayoutDirection`] (`Ltr` or `Rtl`) for `id` by walking up the
    /// widget tree to the nearest ancestor with an explicit `Ltr`/`Rtl` direction (defaulting
    /// to `Ltr`).
    pub fn resolved_direction(&self, id: WidgetId) -> LayoutDirection {
        let Some(tree) = self.widget_tree() else {
            return LayoutDirection::Ltr;
        };
        let mut current = Some(id);
        let mut steps = tree.len().saturating_add(1);
        while let Some(cur) = current {
            if steps == 0 {
                break;
            }
            steps -= 1;
            let Some(widget) = tree.get(cur) else {
                break;
            };
            if let Some(dir) = widget.style().and_then(|s| s.direction) {
                match dir {
                    LayoutDirection::Ltr => return LayoutDirection::Ltr,
                    LayoutDirection::Rtl => return LayoutDirection::Rtl,
                    LayoutDirection::Inherit => {}
                }
            }
            current = widget.parent();
        }
        LayoutDirection::Ltr
    }

    /// Returns the resolved [`LayoutDirection`] for the currently focused widget (or the root
    /// widget when nothing is focused).
    pub fn focused_direction(&self) -> LayoutDirection {
        if let Some(id) = self.focused_widget {
            self.resolved_direction(id)
        } else if let Some(tree) = self.widget_tree() {
            self.resolved_direction(tree.root_id())
        } else {
            LayoutDirection::Ltr
        }
    }

    /// Maps a horizontal arrow key (`ArrowLeft` / `ArrowRight`) to a logical step (`+1` forward,
    /// `-1` backward) under `direction`: LTR maps `ArrowRight -> +1`, `ArrowLeft -> -1`;
    /// RTL mirrors them (`ArrowLeft -> +1`, `ArrowRight -> -1`).
    pub const fn horizontal_arrow_step(key: &Key, direction: LayoutDirection) -> Option<i8> {
        let rtl = direction.is_rtl();
        match key {
            Key::ArrowRight => Some(if rtl { -1 } else { 1 }),
            Key::ArrowLeft => Some(if rtl { 1 } else { -1 }),
            _ => None,
        }
    }

    /// Moves focus forward or backward along the inline axis according to `key` (`ArrowLeft` /
    /// `ArrowRight`) and the focused widget's resolved [`LayoutDirection`].
    pub fn focus_horizontal(&mut self, key: Key) -> Option<WidgetId> {
        let step = Self::horizontal_arrow_step(&key, self.focused_direction())?;
        self.cycle_focus(step > 0)
    }

    /// Layout-aware [`Self::focus_horizontal`] that scrolls the newly focused widget into view.
    pub fn focus_horizontal_with_layout(
        &mut self,
        layout: &LayoutTree,
        key: Key,
    ) -> Option<WidgetId> {
        let next = self.focus_horizontal(key);
        if let Some(id) = next {
            self.scroll_into_view(layout, id);
        }
        next
    }

    pub(super) fn cycle_focus(&mut self, forward: bool) -> Option<WidgetId> {
        let focusables = self.collect_focusable_preorder();
        if focusables.is_empty() {
            let _ = self.set_focus(None);
            return None;
        }
        let current_idx = self
            .focused_widget
            .and_then(|cur| focusables.iter().position(|&id| id == cur));
        let next = match (forward, current_idx) {
            (true, Some(idx)) => focusables[(idx + 1) % focusables.len()],
            (true, None) => focusables[0],
            (false, Some(0)) | (false, None) => focusables[focusables.len() - 1],
            (false, Some(idx)) => focusables[idx - 1],
        };
        let _ = self.set_focus(Some(next));
        Some(next)
    }

    fn collect_focusable_preorder(&self) -> Vec<WidgetId> {
        let Some(tree) = self.widget_tree() else {
            return Vec::new();
        };
        let start = self.top_modal_overlay().unwrap_or_else(|| tree.root_id());
        self.collect_focusable_in_subtree(start)
    }

    pub(super) fn collect_focusable_in_subtree(&self, root: WidgetId) -> Vec<WidgetId> {
        let Some(tree) = self.widget_tree() else {
            return Vec::new();
        };
        let mut positive: Vec<(i32, usize, WidgetId)> = Vec::new();
        let mut normal: Vec<WidgetId> = Vec::new();
        let mut order_idx = 0usize;
        self.collect_focusable_node(tree, root, &mut positive, &mut normal, &mut order_idx);
        positive.sort_by_key(|&(tab_index, idx, _)| (tab_index, idx));
        let mut out = Vec::with_capacity(positive.len() + normal.len());
        out.extend(positive.into_iter().map(|(_, _, id)| id));
        out.extend(normal);
        out
    }

    fn collect_focusable_node(
        &self,
        tree: &WidgetTree,
        id: WidgetId,
        positive: &mut Vec<(i32, usize, WidgetId)>,
        normal: &mut Vec<WidgetId>,
        order_idx: &mut usize,
    ) {
        let Some(widget) = tree.get(id) else {
            return;
        };
        if self.mounted.get(&id).is_some_and(|entry| entry.inert) {
            return;
        }
        if !self.is_disabled(id)
            && let Some(entry) = self.mounted.get(&id)
        {
            match entry.tab_index {
                Some(n) if n < 0 => {}
                Some(n) if n > 0 => {
                    positive.push((n, *order_idx, id));
                    *order_idx += 1;
                }
                Some(_) => {
                    normal.push(id);
                    *order_idx += 1;
                }
                None if entry.focusable => {
                    normal.push(id);
                    *order_idx += 1;
                }
                None => {}
            }
        }
        for &child_id in widget.children() {
            self.collect_focusable_node(tree, child_id, positive, normal, order_idx);
        }
    }

    /// Dispatches non-bubbling `Event::Focus { focused: false }` and bubbling `Event::FocusOut`
    /// before clearing focus on unmount or when a focused widget becomes unfocusable.
    pub(super) fn dispatch_blur_for_unmount(&self, widget_id: WidgetId) {
        if self.get_widget(widget_id).is_some() {
            let _ = self.dispatch_event(Event::Focus(FocusEvent {
                widget_id,
                focused: false,
            }));
            let _ = self.dispatch_event(Event::FocusOut(FocusEvent {
                widget_id,
                focused: false,
            }));
        }
    }

    /// Moves focus to `target`, enforcing `inert` subtrees and modal focus trapping, then
    /// dispatching non-bubbling `Focus` + bubbling `FocusOut` to the previous target and
    /// non-bubbling `Focus` + bubbling `FocusIn` to the new target.
    pub fn set_focus(&mut self, target: Option<WidgetId>) -> Result<(), Error> {
        if let Some(id) = target {
            if self.get_widget(id).is_none() {
                return Err(Error::WidgetError(format!("widget {:?} not found", id)));
            }
            if self.is_inert(id) {
                return Ok(());
            }
            if let Some(modal_id) = self.top_modal_overlay()
                && !self.is_descendant_of(id, modal_id)
            {
                return Ok(());
            }
        }

        if target == self.focused_widget {
            return Ok(());
        }

        let prev = self.focused_widget;
        self.focused_widget = target;
        self.mark_dirty(RuntimeDirtyFlags::FOCUS);
        self.clock.caret.restart(false);

        if let Some(old_id) = prev {
            if self.get_widget(old_id).is_some() {
                self.dispatch_event(Event::Focus(FocusEvent {
                    widget_id: old_id,
                    focused: false,
                }))?;
                self.dispatch_event(Event::FocusOut(FocusEvent {
                    widget_id: old_id,
                    focused: false,
                }))?;
            }
        }
        if let Some(new_id) = target {
            self.dispatch_event(Event::Focus(FocusEvent {
                widget_id: new_id,
                focused: true,
            }))?;
            self.dispatch_event(Event::FocusIn(FocusEvent {
                widget_id: new_id,
                focused: true,
            }))?;
        }
        Ok(())
    }

    /// Moves focus to `target` like [`Self::set_focus`] and scrolls the newly focused widget into
    /// view inside any scrollable ancestors.
    pub fn set_focus_with_layout(
        &mut self,
        layout: &LayoutTree,
        target: Option<WidgetId>,
    ) -> Result<(), Error> {
        let prev = self.focused_widget;
        self.set_focus(target)?;
        if self.focused_widget != prev
            && let Some(id) = self.focused_widget
        {
            self.scroll_into_view(layout, id);
        }
        Ok(())
    }

    /// Typing into or composing in the focused widget shows the caret again and restarts its
    /// blink, as browsers do.
    pub(super) fn restart_caret_on_input(&self, event: &Event) {
        let target = match event {
            Event::Keyboard(kb) => kb.widget_id,
            Event::Ime(ime) => ime.widget_id,
            _ => return,
        };
        if self.focused_widget == Some(target) {
            self.clock.caret.restart(true);
        }
    }

    /// Routes untargeted keyboard input: `Escape` dismisses the topmost overlay when allowed,
    /// `Tab`/`Shift+Tab` are dispatched to the focused widget first and only cycle focus (trapped
    /// inside any active modal overlay) when neither `preventDefault` nor `stopPropagation` was
    /// returned, and other keys dispatch to the focused widget (returning `Ok(false)` if none).
    pub fn dispatch_keyboard(&mut self, key: Key, modifiers: Modifiers) -> Result<bool, Error> {
        if matches!(key, Key::Escape) && self.try_dismiss_on_escape()? {
            return Ok(true);
        }
        if matches!(key, Key::Tab) {
            if let Some(widget_id) = self.focused_widget {
                let outcome = self.dispatch_event_outcome(Event::Keyboard(KeyboardEvent {
                    widget_id,
                    key,
                    modifiers,
                }))?;
                if outcome.default_prevented || outcome.stopped {
                    return Ok(true);
                }
            }
            self.cycle_focus(!modifiers.shift);
            return Ok(true);
        }

        if let Some(widget_id) = self.focused_widget {
            self.dispatch_event(Event::Keyboard(KeyboardEvent {
                widget_id,
                key,
                modifiers,
            }))?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Layout-aware [`Self::dispatch_keyboard`] that scrolls any newly focused widget into view.
    pub fn dispatch_keyboard_with_layout(
        &mut self,
        layout: &LayoutTree,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let prev = self.focused_widget;
        let res = self.dispatch_keyboard(key, modifiers)?;
        if self.focused_widget != prev
            && let Some(id) = self.focused_widget
        {
            self.scroll_into_view(layout, id);
        }
        Ok(res)
    }

    /// Routes untargeted keyboard input like [`Self::dispatch_keyboard`], returning `Ok(true)`
    /// only when an overlay dismissed, focus cycled, or a widget handler stopped propagation or
    /// prevented default.
    pub fn dispatch_keyboard_handled(
        &mut self,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if matches!(key, Key::Escape) && self.try_dismiss_on_escape()? {
            return Ok(true);
        }
        if matches!(key, Key::Tab) {
            if let Some(widget_id) = self.focused_widget {
                let outcome = self.dispatch_event_outcome(Event::Keyboard(KeyboardEvent {
                    widget_id,
                    key,
                    modifiers,
                }))?;
                if outcome.default_prevented || outcome.stopped {
                    return Ok(true);
                }
            }
            self.cycle_focus(!modifiers.shift);
            return Ok(true);
        }

        if let Some(widget_id) = self.focused_widget {
            self.dispatch_event_with_handled(Event::Keyboard(KeyboardEvent {
                widget_id,
                key,
                modifiers,
            }))
        } else {
            Ok(false)
        }
    }

    /// Layout-aware [`Self::dispatch_keyboard_handled`] that scrolls any newly focused widget into
    /// view.
    pub fn dispatch_keyboard_handled_with_layout(
        &mut self,
        layout: &LayoutTree,
        key: Key,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let prev = self.focused_widget;
        let res = self.dispatch_keyboard_handled(key, modifiers)?;
        if self.focused_widget != prev
            && let Some(id) = self.focused_widget
        {
            self.scroll_into_view(layout, id);
        }
        Ok(res)
    }
}
