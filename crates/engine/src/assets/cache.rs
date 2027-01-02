//! Visibility-gated lazy asset cache with LRU budget enforcement, Sans-I/O async job submission,
//! and OS memory-warning reclamation (ADR-0043 §3.2, ADR-0018).

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use ironside_core::scene::ImageId;

use crate::bitmap::BitmapTextureRegistry;

use super::{
    AssetBudgetConfig, AssetCacheMetrics, AssetLoadJob, AssetLoader, AssetPayload, AssetSpec,
    AssetState, AssetWakeCallback, CompletedLoad, EvictionReport, LazyAssetId, PollCompletedReport,
};

type TaskSpawner = Arc<dyn Fn(AssetLoadJob) + Send + Sync>;

struct AssetEntry {
    spec: AssetSpec,
    loader: AssetLoader,
    state: AssetState,
    payload: Option<AssetPayload>,
    last_visible_frame: Option<u64>,
    generation: u64,
}

/// Manages visibility-gated on-demand asset decoding, LRU resident memory budgets, Sans-I/O
/// background worker handoff to the UI thread, and OS memory-warning reclamation.
pub struct LazyAssetManager {
    config: AssetBudgetConfig,
    next_id: u64,
    current_frame_seq: u64,
    entries: BTreeMap<LazyAssetId, AssetEntry>,
    resident_bytes: usize,
    total_loads: u64,
    total_evictions: u64,
    last_eviction: EvictionReport,
    pending_jobs: VecDeque<AssetLoadJob>,
    completed_queue: Arc<Mutex<VecDeque<CompletedLoad>>>,
    wakeup: Arc<Mutex<Option<AssetWakeCallback>>>,
    spawner: Option<TaskSpawner>,
}

impl Default for LazyAssetManager {
    fn default() -> Self {
        Self::new(AssetBudgetConfig::default())
    }
}

impl LazyAssetManager {
    /// Creates a new [`LazyAssetManager`] bounded by `config`.
    pub fn new(config: AssetBudgetConfig) -> Self {
        Self {
            config,
            next_id: 1,
            current_frame_seq: 0,
            entries: BTreeMap::new(),
            resident_bytes: 0,
            total_loads: 0,
            total_evictions: 0,
            last_eviction: EvictionReport::default(),
            pending_jobs: VecDeque::new(),
            completed_queue: Arc::new(Mutex::new(VecDeque::new())),
            wakeup: Arc::new(Mutex::new(None)),
            spawner: None,
        }
    }

    /// Creates a manager with the default 64 MiB resident budget.
    pub fn with_default_budget() -> Self {
        Self::default()
    }

    /// Installs a host-provided background job submitter (e.g. thread pool, GCD, or executor)
    /// invoked immediately by [`Self::schedule_load_if_visible`].
    ///
    /// When no spawner is installed, jobs queue inside the manager for [`Self::take_pending_jobs`]
    /// or [`Self::run_pending_jobs`].
    pub fn with_task_spawner(
        mut self,
        spawner: impl Fn(AssetLoadJob) + Send + Sync + 'static,
    ) -> Self {
        self.spawner = Some(Arc::new(spawner));
        self
    }

    /// Installs a host wakeup callback invoked whenever a background load finishes and awaits
    /// [`Self::poll_completed`] on the UI thread (aligns with `UiProxy::set_wakeup`).
    pub fn set_wakeup(&self, wakeup: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.wakeup.lock() {
            *slot = Some(Arc::new(wakeup));
        }
    }

    pub fn clear_wakeup(&self) {
        if let Ok(mut slot) = self.wakeup.lock() {
            *slot = None;
        }
    }

    pub fn config(&self) -> AssetBudgetConfig {
        self.config
    }

    /// Updates budget configuration and immediately enforces `max_resident_bytes` while protecting
    /// assets visible in the latest frame.
    pub fn set_budget_config(&mut self, config: AssetBudgetConfig) -> EvictionReport {
        self.config = config;
        let report = self.enforce_lru_budget(self.current_frame_seq);
        self.last_eviction = report.clone();
        report
    }

    /// Registers an asset handle and on-demand loader with zero cold-start decoding or allocation.
    pub fn register(
        &mut self,
        spec: AssetSpec,
        loader: impl Fn() -> Result<AssetPayload, String> + Send + Sync + 'static,
    ) -> LazyAssetId {
        let id = LazyAssetId::new(self.next_id);
        self.next_id += 1;
        self.entries.insert(
            id,
            AssetEntry {
                spec,
                loader: Arc::new(loader),
                state: AssetState::Unloaded,
                payload: None,
                last_visible_frame: None,
                generation: 0,
            },
        );
        id
    }

    /// Unregisters an asset handle and frees any resident payload immediately.
    pub fn unregister(&mut self, id: LazyAssetId) -> bool {
        let Some(removed) = self.entries.remove(&id) else {
            return false;
        };
        if let AssetState::Resident { byte_size, .. } = removed.state {
            self.resident_bytes = self.resident_bytes.saturating_sub(byte_size);
        }
        true
    }

    /// Marks `id` visible in `frame_seq`, refreshing its LRU timestamp if already resident.
    pub fn mark_visible(&mut self, id: LazyAssetId, frame_seq: u64) -> Option<&AssetState> {
        self.current_frame_seq = self.current_frame_seq.max(frame_seq);
        let entry = self.entries.get_mut(&id)?;
        entry.last_visible_frame = Some(frame_seq);
        if let AssetState::Resident {
            last_used_frame, ..
        } = &mut entry.state
        {
            *last_used_frame = frame_seq;
        }
        Some(&entry.state)
    }

    /// Synchronously resolves `id` only if marked visible in `frame_seq`.
    ///
    /// Returns `Ok(None)` without decoding when offscreen or currently loading asynchronously.
    /// Automatically decodes `Unloaded`/`Evicted` assets and enforces LRU budgets.
    pub fn resolve_if_visible(
        &mut self,
        id: LazyAssetId,
        frame_seq: u64,
    ) -> Result<Option<&AssetPayload>, String> {
        self.current_frame_seq = self.current_frame_seq.max(frame_seq);
        let loader = {
            let Some(entry) = self.entries.get_mut(&id) else {
                return Err(format!("unknown lazy asset {id}"));
            };
            if entry.last_visible_frame != Some(frame_seq) {
                return Ok(None);
            }
            match &mut entry.state {
                AssetState::Resident {
                    last_used_frame, ..
                } => {
                    *last_used_frame = frame_seq;
                    None
                }
                AssetState::Loading => return Ok(None),
                AssetState::Failed(err) => return Err(err.clone()),
                AssetState::Unloaded | AssetState::Evicted => Some(Arc::clone(&entry.loader)),
            }
        };

        if let Some(loader) = loader {
            let result = loader();
            let commit_res = self.commit_loaded_payload(id, frame_seq, result);
            let eviction = self.enforce_lru_budget(frame_seq);
            if !eviction.is_empty() {
                self.last_eviction = eviction;
            }
            commit_res?;
        }
        Ok(self.entries.get(&id).and_then(|e| e.payload.as_ref()))
    }

    /// Submits an async background decode job for `id` if visible in `frame_seq` and `Unloaded`
    /// or `Evicted`.
    pub fn schedule_load_if_visible(&mut self, id: LazyAssetId, frame_seq: u64) -> bool {
        self.current_frame_seq = self.current_frame_seq.max(frame_seq);
        let (loader, generation) = {
            let Some(entry) = self.entries.get_mut(&id) else {
                return false;
            };
            if entry.last_visible_frame != Some(frame_seq)
                || !matches!(entry.state, AssetState::Unloaded | AssetState::Evicted)
            {
                return false;
            }
            entry.generation = entry.generation.wrapping_add(1);
            entry.state = AssetState::Loading;
            (Arc::clone(&entry.loader), entry.generation)
        };

        let job = AssetLoadJob {
            id,
            generation,
            frame_seq,
            loader,
            completed_queue: Arc::clone(&self.completed_queue),
            wakeup: Arc::clone(&self.wakeup),
        };
        if let Some(spawner) = &self.spawner {
            spawner(job);
        } else {
            self.pending_jobs.push_back(job);
        }
        true
    }

    /// Drains queued [`AssetLoadJob`]s for execution on a host thread pool or async runtime.
    pub fn take_pending_jobs(&mut self) -> Vec<AssetLoadJob> {
        self.pending_jobs.drain(..).collect()
    }

    /// Executes all queued [`AssetLoadJob`]s inline (single-threaded / WASM fallback).
    pub fn run_pending_jobs(&mut self) -> usize {
        let jobs = self.take_pending_jobs();
        let count = jobs.len();
        for job in jobs {
            job.run();
        }
        count
    }

    /// Drains completed background loads on the UI thread and enforces LRU budgets.
    pub fn poll_completed(&mut self) -> PollCompletedReport {
        let drained: Vec<CompletedLoad> = match self.completed_queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => return PollCompletedReport::default(),
        };

        let mut report = PollCompletedReport::default();
        for item in drained {
            let matches_pending = self.entries.get(&item.id).is_some_and(|e| {
                e.generation == item.generation && matches!(e.state, AssetState::Loading)
            });
            if !matches_pending {
                continue;
            }
            let effective_frame = self.current_frame_seq.max(item.frame_seq);
            match self.commit_loaded_payload(item.id, effective_frame, item.result) {
                Ok(()) => report.loaded.push(item.id),
                Err(err) => report.failed.push((item.id, err)),
            }
        }

        if !report.loaded.is_empty() {
            let eviction = self.enforce_lru_budget(self.current_frame_seq);
            if !eviction.is_empty() {
                self.last_eviction = eviction.clone();
            }
            report.eviction = eviction;
        }
        report
    }

    /// Resets a `Failed` asset back to `Unloaded` so its next visibility pass retries loading.
    pub fn retry_failed(&mut self, id: LazyAssetId) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        if matches!(entry.state, AssetState::Failed(_)) {
            entry.state = AssetState::Unloaded;
            true
        } else {
            false
        }
    }

    /// Reclaims non-visible resident assets on mobile/OS memory warnings while preserving every
    /// handle in `active_visible_ids`.
    pub fn on_memory_warning(&mut self, active_visible_ids: &[LazyAssetId]) -> EvictionReport {
        let protected: HashSet<LazyAssetId> = active_visible_ids.iter().copied().collect();
        let ratio = if self.config.evict_to_ratio_on_warning.is_finite() {
            self.config.evict_to_ratio_on_warning.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let evict_all_non_visible = ratio <= 0.0;
        let target_bytes =
            ((self.config.max_resident_bytes as f64) * f64::from(ratio)).floor() as usize;

        let mut candidates = self.collect_lru_candidates(|id, _| !protected.contains(&id));
        candidates.sort_by_key(|&(frame, id)| (frame, id));

        let mut report = EvictionReport::default();
        for (_, id) in candidates {
            if !evict_all_non_visible && self.resident_bytes <= target_bytes {
                break;
            }
            self.evict_entry(id, &mut report);
        }
        self.last_eviction = report.clone();
        report
    }

    /// Uploads or updates a resident `BitmapRgba` asset into `BitmapTextureRegistry` and links its
    /// [`ImageId`] for eviction tracking.
    pub fn sync_bitmap_to_registry(
        &mut self,
        id: LazyAssetId,
        registry: &BitmapTextureRegistry,
    ) -> Option<ImageId> {
        let entry = self.entries.get_mut(&id)?;
        let Some(AssetPayload::BitmapRgba(bitmap)) = &entry.payload else {
            return None;
        };
        if let Some(existing) = entry.spec.linked_image_id
            && registry.replace(existing, bitmap.clone()).is_ok()
        {
            return Some(existing);
        }
        let allocated = registry.insert(bitmap.clone());
        entry.spec.linked_image_id = Some(allocated);
        Some(allocated)
    }

    /// Removes all [`ImageId`]s listed in `report` from `registry`, returning how many were removed.
    pub fn apply_evictions_to_registry(
        report: &EvictionReport,
        registry: &BitmapTextureRegistry,
    ) -> usize {
        report
            .evicted_image_ids
            .iter()
            .filter(|&&img_id| registry.remove(img_id))
            .count()
    }

    pub fn state(&self, id: LazyAssetId) -> Option<&AssetState> {
        self.entries.get(&id).map(|e| &e.state)
    }

    pub fn spec(&self, id: LazyAssetId) -> Option<&AssetSpec> {
        self.entries.get(&id).map(|e| &e.spec)
    }

    pub fn get_resident(&self, id: LazyAssetId) -> Option<&AssetPayload> {
        self.entries.get(&id).and_then(|e| e.payload.as_ref())
    }

    pub fn resident_bytes(&self) -> usize {
        self.resident_bytes
    }

    pub fn last_eviction(&self) -> &EvictionReport {
        &self.last_eviction
    }

    pub fn metrics(&self) -> AssetCacheMetrics {
        let mut metrics = AssetCacheMetrics {
            registered_count: self.entries.len(),
            resident_bytes: self.resident_bytes,
            max_resident_bytes: self.config.max_resident_bytes,
            total_loads: self.total_loads,
            total_evictions: self.total_evictions,
            ..AssetCacheMetrics::default()
        };
        for entry in self.entries.values() {
            match entry.state {
                AssetState::Unloaded => metrics.unloaded_count += 1,
                AssetState::Loading => metrics.loading_count += 1,
                AssetState::Resident { .. } => metrics.resident_count += 1,
                AssetState::Evicted => metrics.evicted_count += 1,
                AssetState::Failed(_) => metrics.failed_count += 1,
            }
        }
        metrics
    }

    fn commit_loaded_payload(
        &mut self,
        id: LazyAssetId,
        frame_seq: u64,
        result: Result<AssetPayload, String>,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&id) else {
            return Err(format!("unknown lazy asset {id}"));
        };
        match result {
            Ok(payload) => {
                if payload.kind() != entry.spec.kind {
                    let msg = format!(
                        "asset kind mismatch for `{}`: expected {:?}, got {:?}",
                        entry.spec.uri,
                        entry.spec.kind,
                        payload.kind()
                    );
                    entry.payload = None;
                    entry.state = AssetState::Failed(msg.clone());
                    return Err(msg);
                }
                if let AssetState::Resident { byte_size, .. } = entry.state {
                    self.resident_bytes = self.resident_bytes.saturating_sub(byte_size);
                }
                let byte_size = payload.byte_size();
                entry.payload = Some(payload);
                entry.state = AssetState::Resident {
                    byte_size,
                    last_used_frame: frame_seq,
                };
                self.resident_bytes = self.resident_bytes.saturating_add(byte_size);
                self.total_loads += 1;
                Ok(())
            }
            Err(err) => {
                entry.payload = None;
                entry.state = AssetState::Failed(err.clone());
                Err(err)
            }
        }
    }

    fn enforce_lru_budget(&mut self, protected_frame: u64) -> EvictionReport {
        if self.resident_bytes <= self.config.max_resident_bytes {
            return EvictionReport::default();
        }
        let mut candidates =
            self.collect_lru_candidates(|_, e| e.last_visible_frame != Some(protected_frame));
        candidates.sort_by_key(|&(frame, id)| (frame, id));

        let mut report = EvictionReport::default();
        for (_, id) in candidates {
            if self.resident_bytes <= self.config.max_resident_bytes {
                break;
            }
            self.evict_entry(id, &mut report);
        }
        report
    }

    fn collect_lru_candidates(
        &self,
        predicate: impl Fn(LazyAssetId, &AssetEntry) -> bool,
    ) -> Vec<(u64, LazyAssetId)> {
        self.entries
            .iter()
            .filter_map(|(&id, entry)| {
                if !predicate(id, entry) {
                    return None;
                }
                match entry.state {
                    AssetState::Resident {
                        last_used_frame, ..
                    } => Some((last_used_frame, id)),
                    _ => None,
                }
            })
            .collect()
    }

    fn evict_entry(&mut self, id: LazyAssetId, report: &mut EvictionReport) {
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        if let AssetState::Resident { byte_size, .. } = entry.state {
            entry.payload = None;
            entry.state = AssetState::Evicted;
            self.resident_bytes = self.resident_bytes.saturating_sub(byte_size);
            self.total_evictions += 1;
            report.freed_bytes = report.freed_bytes.saturating_add(byte_size);
            report.evicted_ids.push(id);
            if let Some(image_id) = entry.spec.linked_image_id {
                report.evicted_image_ids.push(image_id);
            }
        }
    }
}
