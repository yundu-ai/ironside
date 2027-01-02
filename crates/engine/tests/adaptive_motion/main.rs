//! Integration tests for ADR-0036 §3 Adaptive High-Refresh Physical Motion Engine:
//! multi-refresh-rate trajectory parity (60/90/120/144/240Hz), interruptible velocity-inheriting
//! analytical springs, cubic-bezier/keyframe/stagger choreography, compositor-layer dirty tracking,
//! global reduced-motion downgrade, and strict zero idle wakeups.

mod choreography_and_layers;
mod reduced_motion_and_idle;
mod refresh_rate_parity;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_engine::runtime::{DisplayRefreshRate, Runtime};

pub const NS_PER_MS: u64 = 1_000_000;

pub struct DummyRoot;
impl Component for DummyRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text("motion-host")
    }
}

pub fn step_runtime_at_rate_to(rt: &mut Runtime, rate: DisplayRefreshRate, target_ns: u64) {
    let step = rate.frame_interval_ns();
    while rt.now_ns() < target_ns {
        let next = rt.now_ns().saturating_add(step).min(target_ns);
        rt.advance_to_ns(next);
    }
}
