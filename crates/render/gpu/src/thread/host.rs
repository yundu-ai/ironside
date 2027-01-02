//! Dedicated native render submission thread exclusively owning [`GpuRenderer`] (ADR-0029).

use std::collections::VecDeque;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use ironside_core::geometry::Size;
use ironside_core::scene::ImageId;
use ironside_core::types::Error;

use crate::frame::HeadlessFrame;
use crate::renderer::GpuRenderer;

use super::mailbox::ConsecutiveErrorTracker;
use super::upload_queue::{DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES, TextureUploadQueue};
use super::{
    ConflatingMailbox, RenderFrameSnapshot, RenderThreadStats, RenderThreadStatus,
    RgbaTextureUpload,
};

type StatusCallback = Arc<dyn Fn(RenderThreadStatus) + Send + Sync>;

enum ControlCommand {
    SyncTextures {
        uploads: Vec<RgbaTextureUpload>,
        removals: Vec<ImageId>,
    },
    Resize {
        logical_size: Size<f32>,
        scale_factor: f32,
        ack: Sender<Result<(), Error>>,
    },
    Resume {
        logical_size: Size<f32>,
        scale_factor: f32,
        ack: Sender<Result<(), Error>>,
    },
    SuspendAndReleaseSurface {
        ack: Sender<Result<(), Error>>,
    },
    RenderReadback {
        snapshot: RenderFrameSnapshot,
        reply: Sender<Result<HeadlessFrame, Error>>,
    },
    Shutdown {
        ack: Sender<RenderThreadStats>,
    },
}

struct SharedControl {
    mailbox: ConflatingMailbox,
    commands: Mutex<CommandQueue>,
    wake: Condvar,
    status_callback: Option<StatusCallback>,
}

struct CommandQueue {
    high_priority: VecDeque<ControlCommand>,
    flush_waiters: Vec<Sender<RenderThreadStats>>,
    notify_seq: u64,
    stopped: bool,
}

impl SharedControl {
    fn notify_status(&self, next: RenderThreadStatus) {
        if self.mailbox.set_status(next).is_some()
            && let Some(cb) = self.status_callback.as_ref()
        {
            cb(next);
        }
        if let Ok(mut queue) = self.commands.lock() {
            queue.notify_seq = queue.notify_seq.wrapping_add(1);
        }
        self.wake.notify_all();
    }

    fn push_command(&self, cmd: ControlCommand) -> Result<(), Error> {
        let mut queue = self
            .commands
            .lock()
            .map_err(|_| Error::RenderError("render thread control lock poisoned".into()))?;
        if queue.stopped {
            return Err(Error::RenderError("render thread already shut down".into()));
        }
        queue.high_priority.push_back(cmd);
        drop(queue);
        self.wake.notify_one();
        Ok(())
    }
}

/// Dedicated render submission thread owning a [`GpuRenderer`] exclusively behind a 1-slot
/// [`ConflatingMailbox`] and synchronous lifecycle barriers.
pub struct RenderThreadHost {
    shared: Arc<SharedControl>,
    join_handle: Option<JoinHandle<()>>,
}

impl RenderThreadHost {
    /// Spawns a dedicated render thread exclusively owning `renderer`.
    pub fn spawn(renderer: GpuRenderer) -> Result<Self, Error> {
        Self::spawn_internal(renderer, None)
    }

    /// Spawns a dedicated render thread with a host status callback invoked on lifecycle changes
    /// (including [`RenderThreadStatus::Suspended`] and [`RenderThreadStatus::DeviceLost`]).
    pub fn spawn_with_status_callback(
        renderer: GpuRenderer,
        on_status: impl Fn(RenderThreadStatus) + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        Self::spawn_internal(renderer, Some(Arc::new(on_status)))
    }

    fn spawn_internal(
        renderer: GpuRenderer,
        status_callback: Option<StatusCallback>,
    ) -> Result<Self, Error> {
        let shared = Arc::new(SharedControl {
            mailbox: ConflatingMailbox::new(),
            commands: Mutex::new(CommandQueue {
                high_priority: VecDeque::new(),
                flush_waiters: Vec::new(),
                notify_seq: 0,
                stopped: false,
            }),
            wake: Condvar::new(),
            status_callback,
        });

        let lost_shared = Arc::clone(&shared);
        renderer.set_device_lost_callback(move |_reason_msg| {
            lost_shared.notify_status(RenderThreadStatus::DeviceLost);
        });

        let worker_shared = Arc::clone(&shared);
        let join_handle = thread::Builder::new()
            .name("ironside-render-thread".into())
            .spawn(move || render_thread_loop(renderer, worker_shared))
            .map_err(|err| {
                Error::RenderError(format!("failed to spawn ironside render thread: {err}"))
            })?;

        Ok(Self {
            shared,
            join_handle: Some(join_handle),
        })
    }

    /// Non-blockingly submits a new frame snapshot into the 1-slot conflating mailbox.
    ///
    /// If the render thread is busy, any older unconsumed snapshot is overwritten and counted in
    /// `dropped_frames`. Returns `false` if suspended, device-lost, or shut down.
    pub fn submit_frame(&self, snapshot: RenderFrameSnapshot) -> bool {
        let accepted = self.shared.mailbox.submit(snapshot);
        if accepted {
            if let Ok(mut queue) = self.shared.commands.lock() {
                queue.notify_seq = queue.notify_seq.wrapping_add(1);
            }
            self.shared.wake.notify_one();
        }
        accepted
    }

    /// Non-blockingly enqueues RGBA8 bitmap texture uploads and removals on the render thread.
    ///
    /// Executed ahead of subsequently submitted frames so scenes referencing newly uploaded images
    /// always observe resident GPU textures without blocking the UI thread.
    pub fn sync_textures(
        &self,
        uploads: Vec<RgbaTextureUpload>,
        removals: Vec<ImageId>,
    ) -> Result<(), Error> {
        if uploads.is_empty() && removals.is_empty() {
            return Ok(());
        }
        self.shared
            .push_command(ControlCommand::SyncTextures { uploads, removals })
    }

    /// Synchronous resize barrier: waits for any in-flight frame to finish, reconfigures the
    /// renderer's surface/lifecycle to `(logical_size, scale_factor)`, and returns.
    pub fn resize_barrier(&self, logical_size: Size<f32>, scale_factor: f32) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.shared.push_command(ControlCommand::Resize {
            logical_size,
            scale_factor,
            ack: tx,
        })?;
        rx.recv()
            .map_err(|_| Error::RenderError("render thread exited during resize barrier".into()))?
    }

    /// Synchronous resume barrier: exits [`RenderThreadStatus::Suspended`] and reconfigures size.
    pub fn resume_barrier(&self, logical_size: Size<f32>, scale_factor: f32) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.shared.push_command(ControlCommand::Resume {
            logical_size,
            scale_factor,
            ack: tx,
        })?;
        rx.recv()
            .map_err(|_| Error::RenderError("render thread exited during resume barrier".into()))?
    }

    /// Synchronous backgrounding barrier: waits for any in-flight frame and GPU work to drain,
    /// releases the active presentation surface, discards stale queued frames, and transitions to
    /// [`RenderThreadStatus::Suspended`].
    pub fn suspend_and_release_surface_barrier(&self) -> Result<(), Error> {
        let (tx, rx) = mpsc::channel();
        self.shared
            .push_command(ControlCommand::SuspendAndReleaseSurface { ack: tx })?;
        rx.recv()
            .map_err(|_| Error::RenderError("render thread exited during suspend barrier".into()))?
    }

    /// Synchronously renders `snapshot` on the render thread and reads back RGBA8 pixels.
    pub fn render_readback_sync(
        &self,
        snapshot: RenderFrameSnapshot,
    ) -> Result<HeadlessFrame, Error> {
        let (tx, rx) = mpsc::channel();
        self.shared.push_command(ControlCommand::RenderReadback {
            snapshot,
            reply: tx,
        })?;
        rx.recv()
            .map_err(|_| Error::RenderError("render thread exited during readback".into()))?
    }

    /// Waits until any currently pending frame in the mailbox has rendered and GPU work drained.
    pub fn flush_barrier(&self) -> Result<RenderThreadStats, Error> {
        let (tx, rx) = mpsc::channel();
        {
            let mut queue =
                self.shared.commands.lock().map_err(|_| {
                    Error::RenderError("render thread control lock poisoned".into())
                })?;
            if queue.stopped {
                return Ok(self.shared.mailbox.stats());
            }
            queue.flush_waiters.push(tx);
        }
        self.shared.wake.notify_one();
        rx.recv()
            .map_err(|_| Error::RenderError("render thread exited during flush barrier".into()))
    }

    /// Escalates the render thread to [`RenderThreadStatus::DeviceLost`] (e.g. when the platform
    /// host receives an OS GPU-reset notification), discarding pending frames and invoking the
    /// status callback.
    pub fn notify_device_lost(&self) {
        self.shared.notify_status(RenderThreadStatus::DeviceLost);
    }

    /// Returns a snapshot of cumulative submitted / rendered / dropped frame statistics.
    pub fn stats(&self) -> RenderThreadStats {
        self.shared.mailbox.stats()
    }

    /// Synchronously drains in-flight GPU work, stops and joins the render thread, and returns
    /// final cumulative statistics.
    pub fn shutdown_barrier(mut self) -> RenderThreadStats {
        self.shutdown_inner()
    }

    fn shutdown_inner(&mut self) -> RenderThreadStats {
        let (tx, rx) = mpsc::channel();
        let sent = self
            .shared
            .push_command(ControlCommand::Shutdown { ack: tx })
            .is_ok();
        let stats = if sent {
            rx.recv().unwrap_or_else(|_| self.shared.mailbox.stats())
        } else {
            self.shared.mailbox.stats()
        };
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
        stats
    }
}

impl Drop for RenderThreadHost {
    fn drop(&mut self) {
        if self.join_handle.is_some() {
            let _ = self.shutdown_inner();
        }
    }
}

fn render_thread_loop(mut renderer: GpuRenderer, shared: Arc<SharedControl>) {
    let mut errors = ConsecutiveErrorTracker::new(ConsecutiveErrorTracker::DEFAULT_THRESHOLD);
    let mut pending_uploads = TextureUploadQueue::new(DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES);
    let mut last_surface_snapshot: Option<RenderFrameSnapshot> = None;

    loop {
        let next_work = wait_for_next_work(&shared, !pending_uploads.is_empty());
        match next_work {
            WorkItem::Command(cmd) => match cmd {
                ControlCommand::SyncTextures { uploads, removals } => {
                    if shared.mailbox.status() != RenderThreadStatus::DeviceLost {
                        for id in removals {
                            pending_uploads.remove(id);
                            renderer.remove_rgba_texture(id);
                        }
                        pending_uploads.enqueue(uploads);
                        pending_uploads.drain_into_renderer(&mut renderer, false);
                    }
                }
                ControlCommand::Resize {
                    logical_size,
                    scale_factor,
                    ack,
                } => {
                    let res = if shared.mailbox.status() == RenderThreadStatus::DeviceLost {
                        Err(Error::RenderError(
                            "render thread in DeviceLost state".into(),
                        ))
                    } else {
                        renderer.resize(logical_size, scale_factor);
                        Ok(())
                    };
                    let _ = ack.send(res);
                }
                ControlCommand::Resume {
                    logical_size,
                    scale_factor,
                    ack,
                } => {
                    let res = if shared.mailbox.status() == RenderThreadStatus::DeviceLost {
                        Err(Error::RenderError(
                            "render thread in DeviceLost state".into(),
                        ))
                    } else {
                        renderer.resume(logical_size, scale_factor);
                        errors.record_success();
                        shared.notify_status(RenderThreadStatus::Running);
                        Ok(())
                    };
                    let _ = ack.send(res);
                }
                ControlCommand::SuspendAndReleaseSurface { ack } => {
                    let _ = shared.mailbox.discard_pending();
                    last_surface_snapshot = None;
                    let res = renderer.suspend_and_release_surface();
                    if shared.mailbox.status() != RenderThreadStatus::DeviceLost {
                        shared.notify_status(RenderThreadStatus::Suspended);
                    }
                    let _ = ack.send(res);
                }
                ControlCommand::RenderReadback { snapshot, reply } => {
                    let res = if shared.mailbox.status() == RenderThreadStatus::DeviceLost {
                        Err(Error::RenderError(
                            "render thread in DeviceLost state".into(),
                        ))
                    } else {
                        pending_uploads.drain_into_renderer(&mut renderer, true);
                        match renderer.render_to_rgba(
                            &snapshot.scene,
                            snapshot.logical_size,
                            snapshot.scale_factor,
                        ) {
                            Ok(frame) => {
                                errors.record_success();
                                shared.mailbox.record_direct_render(snapshot.frame_id);
                                Ok(frame)
                            }
                            Err(err) => {
                                if errors.record_failure() {
                                    shared.notify_status(RenderThreadStatus::DeviceLost);
                                }
                                Err(err)
                            }
                        }
                    };
                    let _ = reply.send(res);
                }
                ControlCommand::Shutdown { ack } => {
                    pending_uploads.clear();
                    drop(last_surface_snapshot.take());
                    let _ = renderer.poll_gpu_callbacks();
                    shared.mailbox.close();
                    let final_stats = shared.mailbox.stats();
                    if let Ok(mut queue) = shared.commands.lock() {
                        queue.stopped = true;
                        for waiter in queue.flush_waiters.drain(..) {
                            let _ = waiter.send(final_stats);
                        }
                    }
                    let _ = ack.send(final_stats);
                    break;
                }
            },
            WorkItem::Frame(snapshot) => {
                if shared.mailbox.status() != RenderThreadStatus::Running {
                    shared.mailbox.mark_dropped();
                    continue;
                }
                pending_uploads.drain_into_renderer(&mut renderer, false);
                let result = if renderer.has_surface() {
                    renderer.render_to_surface(&snapshot.scene).map(|_| ())
                } else {
                    renderer
                        .submit_headless_frame(
                            &snapshot.scene,
                            snapshot.logical_size,
                            snapshot.scale_factor,
                        )
                        .and_then(|()| renderer.poll_gpu_callbacks())
                };
                match result {
                    Ok(()) => {
                        errors.record_success();
                        shared.mailbox.mark_rendered(snapshot.frame_id);
                        last_surface_snapshot = (renderer.has_surface()
                            && !pending_uploads.is_empty())
                        .then_some(snapshot);
                    }
                    Err(_) => {
                        shared.mailbox.mark_dropped();
                        if errors.record_failure() {
                            pending_uploads.clear();
                            last_surface_snapshot = None;
                            shared.notify_status(RenderThreadStatus::DeviceLost);
                        }
                    }
                }
            }
            WorkItem::DrainPendingUploads => {
                if shared.mailbox.status() == RenderThreadStatus::DeviceLost {
                    pending_uploads.clear();
                    last_surface_snapshot = None;
                    continue;
                }
                let uploaded = pending_uploads.drain_into_renderer(&mut renderer, false);
                if uploaded > 0
                    && renderer.has_surface()
                    && shared.mailbox.status() == RenderThreadStatus::Running
                    && let Some(snap) = last_surface_snapshot.as_ref()
                {
                    let _ = renderer.render_to_surface(&snap.scene);
                }
                if pending_uploads.is_empty() {
                    last_surface_snapshot = None;
                }
            }
            WorkItem::Flush(waiters) => {
                if shared.mailbox.status() != RenderThreadStatus::DeviceLost {
                    pending_uploads.drain_into_renderer(&mut renderer, true);
                }
                let _ = renderer.poll_gpu_callbacks();
                let stats = shared.mailbox.stats();
                for waiter in waiters {
                    let _ = waiter.send(stats);
                }
            }
            WorkItem::Exit => break,
        }
    }
}

enum WorkItem {
    Command(ControlCommand),
    Frame(RenderFrameSnapshot),
    DrainPendingUploads,
    Flush(Vec<Sender<RenderThreadStats>>),
    Exit,
}

fn wait_for_next_work(shared: &SharedControl, has_pending_uploads: bool) -> WorkItem {
    let Ok(mut queue) = shared.commands.lock() else {
        return WorkItem::Exit;
    };
    loop {
        // High-priority barriers always preempt frame floods so resize/background/shutdown never starve.
        if let Some(cmd) = queue.high_priority.pop_front() {
            return WorkItem::Command(cmd);
        }
        if let Some(frame) = shared.mailbox.try_take() {
            return WorkItem::Frame(frame);
        }
        if has_pending_uploads {
            return WorkItem::DrainPendingUploads;
        }
        if !queue.flush_waiters.is_empty() {
            let waiters = std::mem::take(&mut queue.flush_waiters);
            return WorkItem::Flush(waiters);
        }
        if queue.stopped {
            return WorkItem::Exit;
        }
        let Ok(next) = shared.wake.wait(queue) else {
            return WorkItem::Exit;
        };
        queue = next;
    }
}
