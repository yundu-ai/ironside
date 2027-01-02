use std::sync::Arc;

use ironside_core::geometry::Size;
use ironside_core::scene::{ImageId, RenderScene};

use super::mailbox::ConsecutiveErrorTracker;
use super::upload_queue::TextureUploadQueue;
use super::{ConflatingMailbox, RenderFrameSnapshot, RenderThreadStatus, RgbaTextureUpload};

fn dummy_snapshot(frame_id: u64) -> RenderFrameSnapshot {
    RenderFrameSnapshot::new(
        Arc::new(RenderScene::new()),
        Size::new(64.0, 64.0),
        1.0,
        frame_id,
    )
}

#[test]
fn conflating_mailbox_overwrites_stale_frames_and_preserves_counter_invariant() {
    let mailbox = ConflatingMailbox::new();
    assert!(!mailbox.has_pending());

    for id in 1..=10 {
        assert!(mailbox.submit(dummy_snapshot(id)));
    }
    assert!(mailbox.has_pending());

    let latest = mailbox.try_take().expect("latest frame present");
    assert_eq!(latest.frame_id, 10);
    assert!(mailbox.try_take().is_none());
    mailbox.mark_rendered(latest.frame_id);

    let stats = mailbox.stats();
    assert_eq!(stats.submitted_frames, 10);
    assert_eq!(stats.rendered_frames, 1);
    assert_eq!(stats.dropped_frames, 9);
    assert_eq!(stats.last_rendered_frame_id, Some(10));
    assert_eq!(
        stats.submitted_frames,
        stats.rendered_frames + stats.dropped_frames
    );
}

#[test]
fn conflating_mailbox_respects_suspended_device_lost_and_closed_states() {
    let mailbox = ConflatingMailbox::new();
    assert!(mailbox.submit(dummy_snapshot(1)));

    // Transitioning to Suspended drops the queued frame and rejects new frames as dropped.
    assert_eq!(
        mailbox.set_status(RenderThreadStatus::Suspended),
        Some(RenderThreadStatus::Running)
    );
    assert!(!mailbox.has_pending());
    assert!(!mailbox.submit(dummy_snapshot(2)));
    let stats = mailbox.stats();
    assert_eq!(stats.submitted_frames, 2);
    assert_eq!(stats.dropped_frames, 2);
    assert_eq!(stats.status, RenderThreadStatus::Suspended);

    // Resuming accepts frames again.
    mailbox.set_status(RenderThreadStatus::Running);
    assert!(mailbox.submit(dummy_snapshot(3)));
    assert!(mailbox.has_pending());

    // DeviceLost drops queued frame and permanently refuses submissions.
    mailbox.set_status(RenderThreadStatus::DeviceLost);
    assert!(!mailbox.has_pending());
    assert!(!mailbox.submit(dummy_snapshot(4)));
    assert_eq!(mailbox.status(), RenderThreadStatus::DeviceLost);

    mailbox.close();
    assert!(mailbox.is_closed());
    assert_eq!(mailbox.status(), RenderThreadStatus::DeviceLost);
}

#[test]
fn consecutive_error_tracker_resets_on_success_and_trips_at_threshold() {
    let mut tracker = ConsecutiveErrorTracker::new(3);
    assert!(!tracker.record_failure());
    assert!(!tracker.record_failure());
    tracker.record_success();
    assert!(!tracker.record_failure());
    assert!(!tracker.record_failure());
    assert!(tracker.record_failure());
}

fn make_upload(id: u64, byte_len: usize, fill: u8) -> RgbaTextureUpload {
    RgbaTextureUpload {
        id: ImageId::new(id),
        width: (byte_len / 4).max(1) as u32,
        height: 1,
        rgba: vec![fill; byte_len],
    }
}

#[test]
fn texture_upload_queue_enforces_per_frame_budget_and_prevents_oversized_starvation() {
    let mut queue = TextureUploadQueue::new(64);
    queue.enqueue(vec![
        make_upload(1, 32, 10),
        make_upload(2, 32, 20),
        make_upload(3, 32, 30),
        make_upload(4, 128, 40), // Larger than the 64-byte frame budget.
        make_upload(5, 16, 50),
    ]);

    // Frame 1: fits uploads 1 + 2 (64 bytes), defers 3, 4, 5.
    let mut batch1 = Vec::new();
    assert_eq!(queue.drain_frame_budget(|u| batch1.push(u.id.0)), 2);
    assert_eq!(batch1, vec![1, 2]);
    assert_eq!(queue.len(), 3);

    // Frame 2: fits upload 3 (32 bytes); upload 4 (128 bytes) would exceed 64, so defers 4 & 5.
    let mut batch2 = Vec::new();
    assert_eq!(queue.drain_frame_budget(|u| batch2.push(u.id.0)), 1);
    assert_eq!(batch2, vec![3]);
    assert_eq!(queue.len(), 2);

    // Frame 3: upload 4 is larger than budget (128 > 64), still uploads 1 item to avoid starvation.
    let mut batch3 = Vec::new();
    assert_eq!(queue.drain_frame_budget(|u| batch3.push(u.id.0)), 1);
    assert_eq!(batch3, vec![4]);
    assert_eq!(queue.len(), 1);

    // Frame 4: final item drains cleanly.
    let mut batch4 = Vec::new();
    assert_eq!(queue.drain_frame_budget(|u| batch4.push(u.id.0)), 1);
    assert_eq!(batch4, vec![5]);
    assert!(queue.is_empty());
}

#[test]
fn texture_upload_queue_coalesces_duplicates_and_respects_removals() {
    let mut queue = TextureUploadQueue::new(1024);
    queue.enqueue(vec![
        make_upload(10, 16, 1),
        make_upload(11, 16, 2),
        make_upload(10, 16, 99),
    ]);
    assert_eq!(queue.len(), 2);

    queue.remove(ImageId::new(11));
    assert_eq!(queue.len(), 1);

    let mut uploaded = Vec::new();
    assert_eq!(queue.drain_all(|u| uploaded.push((u.id.0, u.rgba[0]))), 1);
    assert_eq!(uploaded, vec![(10, 99)]);
    assert!(queue.is_empty());
}
