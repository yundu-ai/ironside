//! WHATWG Storage Living Standard conformance tests.
//!
//! Specification: <https://storage.spec.whatwg.org/>
//!
//! Active tests exercise real shipped Ironside production storage APIs:
//! - `ironside_kernel::{InMemoryEventStore, EventStore, PatchRange}` (capacity 0/1/N bounds,
//!   FIFO ring truncation, `oldest_patch_base`, `patches_since` range/gap/floor checks, pruning)
//! - `ironside_kernel::{InMemoryKernelStore, InMemorySnapshotStore, KernelStore, SnapshotStore,
//!   CompactionPolicy, StoreMetadata, SnapshotRecord, StoreError}` (atomic commit, snapshot
//!   checkpoints, monotonic logical clock, approval-safe compaction, NDJSON import/export)
//! - `ironside_debug::providers::{StorageInspectorProvider, StorageEntry, StorageScope, ...}`
//! - `ironside_core::os_capabilities::{MemoryOsCapabilities, SecureStorageKey, SecureStorageEntry}`
//!
//! Unimplemented WHATWG browser Storage primitives (§4.1–§4.4 storage sheds, shelves, keys,
//! buckets, bottles, quota/eviction; §5 `StorageManager` `persisted()`/`persist()`/`estimate()`,
//! secure-context & opaque-origin rules, storage pressure & clear-site-data) are tracked as
//! table-driven Option A `#[ignore = "spec gap: ..."]` acceptance tests in `buckets_quota.rs`.

mod active;
mod buckets_quota;
