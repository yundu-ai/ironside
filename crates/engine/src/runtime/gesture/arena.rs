//! Deterministic, Sans-I/O Gesture Arena and nested scroll delta coordination (ADR-0032).

use std::collections::HashMap;

use ironside_core::style::LayoutDirection;
use ironside_core::types::WidgetId;

use super::physics::ScrollPhysicsProfile;

/// Screen edge from which an OS-level edge back-swipe gesture may originate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenEdge {
    Left,
    Right,
}

/// Allowed scrollable axes for a container or gesture participant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxisLock {
    #[default]
    None,
    Vertical,
    Horizontal,
    Both,
}

impl ScrollAxisLock {
    pub const fn allows_x(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }

    pub const fn allows_y(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }

    pub const fn filter_delta(self, delta: (f32, f32)) -> (f32, f32) {
        (
            if self.allows_x() { delta.0 } else { 0.0 },
            if self.allows_y() { delta.1 } else { 0.0 },
        )
    }
}

/// Recognizer roles competing inside a [`GestureArena`] round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaRecognizerKind {
    Tap,
    DoubleTap,
    LongPress,
    VerticalDrag,
    HorizontalDrag,
    PinchScale,
    EdgeBackSwipe,
}

/// Candidate participant registered along the hit-test chain (innermost to outermost).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaParticipant {
    pub id: u64,
    pub kind: ArenaRecognizerKind,
    pub axis_lock: ScrollAxisLock,
}

/// Resolution output of a [`GestureArena`] event step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArenaOutcome {
    Pending,
    Winner {
        id: u64,
        kind: ArenaRecognizerKind,
        canceled: Vec<u64>,
    },
    EdgeSwipeYielded {
        edge: ScreenEdge,
        canceled: Vec<u64>,
    },
    AllRejected,
}

#[derive(Debug, Clone, Copy)]
struct PointerTrack {
    start_pos: (f32, f32),
    last_pos: (f32, f32),
    start_ms: u64,
    last_ms: u64,
    moved_past_slop: bool,
}

#[derive(Debug, Clone, Copy)]
struct LastTapRecord {
    pos: (f32, f32),
    up_ms: u64,
}

/// Deterministic Sans-I/O Gesture Arena arbitrating competing touch recognizers.
#[derive(Debug)]
pub struct GestureArena {
    profile: ScrollPhysicsProfile,
    layout_direction: LayoutDirection,
    participants: Vec<ArenaParticipant>,
    pointers: HashMap<u64, PointerTrack>,
    winner: Option<(u64, ArenaRecognizerKind)>,
    edge_yielded: Option<ScreenEdge>,
    viewport_width: f32,
    initial_pinch_dist: Option<f32>,
    last_tap: Option<LastTapRecord>,
}

impl Default for GestureArena {
    fn default() -> Self {
        Self::new(ScrollPhysicsProfile::ios())
    }
}

impl GestureArena {
    pub fn new(profile: ScrollPhysicsProfile) -> Self {
        Self {
            profile,
            layout_direction: LayoutDirection::Ltr,
            participants: Vec::new(),
            pointers: HashMap::new(),
            winner: None,
            edge_yielded: None,
            viewport_width: 0.0,
            initial_pinch_dist: None,
            last_tap: None,
        }
    }

    pub fn profile(&self) -> ScrollPhysicsProfile {
        self.profile
    }

    pub fn set_profile(&mut self, profile: ScrollPhysicsProfile) {
        self.profile = profile;
    }

    pub fn layout_direction(&self) -> LayoutDirection {
        self.layout_direction
    }

    pub fn set_layout_direction(&mut self, direction: LayoutDirection) {
        self.layout_direction = direction.resolve(LayoutDirection::Ltr);
    }

    pub fn with_layout_direction(mut self, direction: LayoutDirection) -> Self {
        self.set_layout_direction(direction);
        self
    }

    /// Returns the leading screen edge that initiates OS back-swipe under `direction`
    /// (`ScreenEdge::Left` in LTR, `ScreenEdge::Right` in RTL).
    pub const fn edge_for_back_swipe(direction: LayoutDirection) -> ScreenEdge {
        if direction.is_rtl() {
            ScreenEdge::Right
        } else {
            ScreenEdge::Left
        }
    }

    /// Returns the active back-swipe screen edge for this arena's configured [`LayoutDirection`].
    pub const fn back_swipe_edge(&self) -> ScreenEdge {
        Self::edge_for_back_swipe(self.layout_direction)
    }

    pub fn winner(&self) -> Option<(u64, ArenaRecognizerKind)> {
        self.winner
    }

    pub fn is_edge_yielded(&self) -> Option<ScreenEdge> {
        self.edge_yielded
    }

    pub fn reset(&mut self) {
        self.participants.clear();
        self.pointers.clear();
        self.winner = None;
        self.edge_yielded = None;
        self.initial_pinch_dist = None;
    }

    /// Starts or joins an arena round on pointer down.
    pub fn on_pointer_down(
        &mut self,
        pointer_id: u64,
        pos: (f32, f32),
        viewport_width: f32,
        now_ms: u64,
        participants: &[ArenaParticipant],
    ) -> ArenaOutcome {
        if self.pointers.is_empty() {
            self.reset();
            self.viewport_width = viewport_width.max(0.0);
            self.participants.extend_from_slice(participants);
        }
        self.pointers.insert(
            pointer_id,
            PointerTrack {
                start_pos: pos,
                last_pos: pos,
                start_ms: now_ms,
                last_ms: now_ms,
                moved_past_slop: false,
            },
        );
        if self.pointers.len() == 2 {
            self.initial_pinch_dist = self.current_two_pointer_distance();
        }
        if self.participants.is_empty() {
            ArenaOutcome::AllRejected
        } else {
            ArenaOutcome::Pending
        }
    }

    /// Evaluates pointer motion against competing recognizers.
    pub fn on_pointer_move(
        &mut self,
        pointer_id: u64,
        pos: (f32, f32),
        now_ms: u64,
    ) -> ArenaOutcome {
        if let Some(edge) = self.edge_yielded {
            return ArenaOutcome::EdgeSwipeYielded {
                edge,
                canceled: Vec::new(),
            };
        }
        if let Some((id, kind)) = self.winner {
            if let Some(track) = self.pointers.get_mut(&pointer_id) {
                track.last_pos = pos;
                track.last_ms = now_ms;
            }
            return ArenaOutcome::Winner {
                id,
                kind,
                canceled: Vec::new(),
            };
        }
        let Some(track) = self.pointers.get_mut(&pointer_id) else {
            return ArenaOutcome::Pending;
        };
        let total_dx = pos.0 - track.start_pos.0;
        let total_dy = pos.1 - track.start_pos.1;
        let dist = total_dx.hypot(total_dy);
        let start_x = track.start_pos.0;
        if dist >= self.profile.touch_slop_pt {
            track.moved_past_slop = true;
        }
        track.last_pos = pos;
        track.last_ms = now_ms;

        // 1. Two-finger pinch preempts single-finger recognizers.
        if self.pointers.len() == 2
            && let (Some(init), Some(cur)) =
                (self.initial_pinch_dist, self.current_two_pointer_distance())
            && (cur - init).abs() >= self.profile.pinch_slop_pt
            && let Some(p) = self.find_participant(ArenaRecognizerKind::PinchScale)
        {
            return self.declare_winner(p.id, p.kind);
        }

        if dist < self.profile.touch_slop_pt {
            return ArenaOutcome::Pending;
        }

        // 2. Dominant axis arbitration (single winner prevents diagonal cross-axis leaks).
        let is_horizontal = total_dx.abs() > total_dy.abs();

        // 3. System edge back-swipe yield on horizontal inward drag from the leading back edge
        // (left edge swiping right in LTR; right edge swiping left in RTL).
        if is_horizontal
            && self
                .find_participant(ArenaRecognizerKind::EdgeBackSwipe)
                .is_some()
        {
            let margin = self.profile.edge_swipe_margin_pt;
            match self.back_swipe_edge() {
                ScreenEdge::Left if start_x <= margin && total_dx > 0.0 => {
                    return self.declare_edge_yield(ScreenEdge::Left);
                }
                ScreenEdge::Right
                    if self.viewport_width > 0.0
                        && start_x >= (self.viewport_width - margin)
                        && total_dx < 0.0 =>
                {
                    return self.declare_edge_yield(ScreenEdge::Right);
                }
                _ => {}
            }
        }

        // 4. Match directional drag recognizer (innermost first).
        let preferred = if is_horizontal {
            ArenaRecognizerKind::HorizontalDrag
        } else {
            ArenaRecognizerKind::VerticalDrag
        };
        if let Some(p) = self.find_participant(preferred) {
            return self.declare_winner(p.id, p.kind);
        }

        // Drag crossed slop with no matching drag recognizer -> reject tap/long-press candidates.
        self.participants.clear();
        ArenaOutcome::AllRejected
    }

    /// Evaluates time-based recognizers (LongPress) at monotonic timestamp `now_ms`.
    pub fn poll_time(&mut self, now_ms: u64) -> ArenaOutcome {
        if self.winner.is_some() || self.edge_yielded.is_some() || self.pointers.len() != 1 {
            return ArenaOutcome::Pending;
        }
        let Some(track) = self.pointers.values().next() else {
            return ArenaOutcome::Pending;
        };
        if !track.moved_past_slop
            && now_ms.saturating_sub(track.start_ms) >= self.profile.long_press_ms
            && let Some(p) = self.find_participant(ArenaRecognizerKind::LongPress)
        {
            return self.declare_winner(p.id, p.kind);
        }
        ArenaOutcome::Pending
    }

    /// Resolves Tap / DoubleTap when the last pointer lifts without a prior drag/long-press win.
    pub fn on_pointer_up(&mut self, pointer_id: u64, pos: (f32, f32), now_ms: u64) -> ArenaOutcome {
        let track = self.pointers.remove(&pointer_id);
        if self.pointers.len() < 2 {
            self.initial_pinch_dist = None;
        }
        if self.winner.is_some() || self.edge_yielded.is_some() {
            if self.pointers.is_empty() {
                self.reset();
            }
            return ArenaOutcome::Pending;
        }
        let outcome = if let Some(track) = track
            && !track.moved_past_slop
        {
            let is_double = self.last_tap.is_some_and(|prev| {
                now_ms.saturating_sub(prev.up_ms) <= self.profile.double_tap_window_ms
                    && (pos.0 - prev.pos.0).hypot(pos.1 - prev.pos.1)
                        <= self.profile.double_tap_slop_pt
            });
            if is_double && let Some(p) = self.find_participant(ArenaRecognizerKind::DoubleTap) {
                self.last_tap = None;
                self.declare_winner(p.id, p.kind)
            } else if let Some(p) = self.find_participant(ArenaRecognizerKind::Tap) {
                self.last_tap = Some(LastTapRecord { pos, up_ms: now_ms });
                self.declare_winner(p.id, p.kind)
            } else {
                ArenaOutcome::AllRejected
            }
        } else {
            ArenaOutcome::AllRejected
        };
        if self.pointers.is_empty() {
            self.reset();
        }
        outcome
    }

    pub fn on_pointer_cancel(&mut self, pointer_id: u64) {
        self.pointers.remove(&pointer_id);
        if self.pointers.is_empty() {
            self.reset();
        }
    }

    fn find_participant(&self, kind: ArenaRecognizerKind) -> Option<ArenaParticipant> {
        self.participants.iter().copied().find(|p| p.kind == kind)
    }

    fn declare_winner(&mut self, id: u64, kind: ArenaRecognizerKind) -> ArenaOutcome {
        let canceled: Vec<u64> = self
            .participants
            .iter()
            .filter(|p| p.id != id)
            .map(|p| p.id)
            .collect();
        self.winner = Some((id, kind));
        ArenaOutcome::Winner { id, kind, canceled }
    }

    fn declare_edge_yield(&mut self, edge: ScreenEdge) -> ArenaOutcome {
        let canceled: Vec<u64> = self.participants.iter().map(|p| p.id).collect();
        self.edge_yielded = Some(edge);
        ArenaOutcome::EdgeSwipeYielded { edge, canceled }
    }

    fn current_two_pointer_distance(&self) -> Option<f32> {
        if self.pointers.len() != 2 {
            return None;
        }
        let mut iter = self.pointers.values();
        let a = iter.next()?.last_pos;
        let b = iter.next()?.last_pos;
        Some((a.0 - b.0).hypot(a.1 - b.1))
    }
}

/// Scrollable container slot used for nested scroll delta handoff (innermost to outermost).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NestedScrollContainer {
    pub id: WidgetId,
    pub axis_lock: ScrollAxisLock,
    pub offset: (f32, f32),
    pub max_offset: (f32, f32),
}

/// Result of distributing a scroll delta along a nested scroll container chain.
#[derive(Debug, Clone, PartialEq)]
pub struct NestedScrollResult {
    pub consumed: Vec<(WidgetId, (f32, f32))>,
    pub remaining: (f32, f32),
}

/// Distributes `delta` from innermost to outermost scrollable container, respecting each
/// container's [`ScrollAxisLock`] and handing off unconsumed boundary overflow upward.
pub fn resolve_nested_scroll_delta(
    chain: &[NestedScrollContainer],
    delta: (f32, f32),
) -> NestedScrollResult {
    let mut rem_x = if delta.0.is_finite() { delta.0 } else { 0.0 };
    let mut rem_y = if delta.1.is_finite() { delta.1 } else { 0.0 };
    let mut consumed = Vec::new();

    for container in chain {
        let mut used_x = 0.0;
        let mut used_y = 0.0;
        if container.axis_lock.allows_x() && rem_x.abs() > 1e-5 {
            let max_x = container.max_offset.0.max(0.0);
            let next_x = (container.offset.0 + rem_x).clamp(0.0, max_x);
            used_x = next_x - container.offset.0;
            rem_x -= used_x;
        }
        if container.axis_lock.allows_y() && rem_y.abs() > 1e-5 {
            let max_y = container.max_offset.1.max(0.0);
            let next_y = (container.offset.1 + rem_y).clamp(0.0, max_y);
            used_y = next_y - container.offset.1;
            rem_y -= used_y;
        }
        if used_x.abs() > 1e-5 || used_y.abs() > 1e-5 {
            consumed.push((container.id, (used_x, used_y)));
        }
    }

    // Clamp any remaining delta on axes not allowed by any container in the chain.
    let any_x = chain.iter().any(|c| c.axis_lock.allows_x());
    let any_y = chain.iter().any(|c| c.axis_lock.allows_y());
    if !any_x {
        rem_x = 0.0;
    }
    if !any_y {
        rem_y = 0.0;
    }

    NestedScrollResult {
        consumed,
        remaining: (rem_x, rem_y),
    }
}
