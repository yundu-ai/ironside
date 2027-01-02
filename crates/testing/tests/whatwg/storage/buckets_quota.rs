//! WHATWG Storage §4–§5 WPT-grade conformance vectors: storage sheds, shelves,
//! storage keys, buckets, bottles, quota/eviction, and `StorageManager` API
//! (Option A `#[ignore]` spec-gap matrices).

/// WHATWG Storage §4.1–§4.2: Storage sheds, storage shelves, and storage key
/// derivation (`(origin)` vs partitioned third-party `(origin, top-level-site)`),
/// plus opaque-origin failure handling.
#[test]
#[ignore = "spec gap: WHATWG Storage §4.1–§4.2 — storage sheds, shelves, partitioned storage keys & opaque-origin rejection not yet implemented"]
fn whatwg_4_1_4_2_sheds_shelves_and_storage_key_derivation() {
    #[derive(Debug)]
    struct StorageKeyCase {
        desc: &'static str,
        origin: &'static str,
        top_level_site: Option<&'static str>,
        partitioned: bool,
        expected_key: Result<&'static str, &'static str>,
    }

    let cases: &[StorageKeyCase] = &[
        StorageKeyCase {
            desc: "first-party HTTPS origin derives unpartitioned (origin) key",
            origin: "https://app.example",
            top_level_site: Some("https://app.example"),
            partitioned: false,
            expected_key: Ok("(https://app.example)"),
        },
        StorageKeyCase {
            desc: "first-party subdomain shares top-level site when partitioned",
            origin: "https://sub.app.example",
            top_level_site: Some("https://app.example"),
            partitioned: true,
            expected_key: Ok("(https://sub.app.example, https://app.example)"),
        },
        StorageKeyCase {
            desc: "third-party iframe partitioned by top-level site A",
            origin: "https://widget.cdn.example",
            top_level_site: Some("https://site-a.example"),
            partitioned: true,
            expected_key: Ok("(https://widget.cdn.example, https://site-a.example)"),
        },
        StorageKeyCase {
            desc: "same third-party origin under top-level site B gets distinct shelf",
            origin: "https://widget.cdn.example",
            top_level_site: Some("https://site-b.example"),
            partitioned: true,
            expected_key: Ok("(https://widget.cdn.example, https://site-b.example)"),
        },
        StorageKeyCase {
            desc: "different port on same host produces distinct storage shelf",
            origin: "https://app.example:8443",
            top_level_site: Some("https://app.example"),
            partitioned: false,
            expected_key: Ok("(https://app.example:8443)"),
        },
        StorageKeyCase {
            desc: "different scheme (http vs https) produces distinct storage shelf",
            origin: "http://app.example",
            top_level_site: Some("http://app.example"),
            partitioned: false,
            expected_key: Ok("(http://app.example)"),
        },
        StorageKeyCase {
            desc: "opaque null origin (sandboxed iframe) returns failure / no shelf",
            origin: "null",
            top_level_site: Some("https://app.example"),
            partitioned: true,
            expected_key: Err("failure: opaque origin"),
        },
        StorageKeyCase {
            desc: "data: URL opaque origin returns failure / no shelf",
            origin: "data:text/html,hello",
            top_level_site: None,
            partitioned: false,
            expected_key: Err("failure: opaque origin"),
        },
        StorageKeyCase {
            desc: "file: opaque origin returns failure when shelf unavailable",
            origin: "file:///tmp/index.html",
            top_level_site: None,
            partitioned: false,
            expected_key: Err("failure: opaque origin"),
        },
    ];

    if let Some(c) = cases.first() {
        let _ = (
            c.desc,
            c.origin,
            c.top_level_site,
            c.partitioned,
            c.expected_key,
        );
        unimplemented!(
            "WHATWG Storage §4.1–§4.2 shed/shelf/key matrix: {} vectors",
            cases.len()
        );
    }
}

/// WHATWG Storage §4.3–§4.4: Storage buckets (`"default"` bucket, `"best-effort"`
/// vs `"persistent"` mode), per-endpoint storage bottles, and quota/usage accounting.
#[test]
#[ignore = "spec gap: WHATWG Storage §4.3–§4.4 — default bucket, per-endpoint bottles & quota/usage accounting not yet implemented"]
fn whatwg_4_3_4_4_buckets_bottles_and_quota_accounting() {
    #[derive(Debug)]
    struct BottleOp {
        desc: &'static str,
        bucket: &'static str,
        endpoint: &'static str,
        write_bytes: u64,
        quota_bytes: u64,
        usage_before: u64,
        expected: Result<u64, &'static str>,
    }

    let cases: &[BottleOp] = &[
        BottleOp {
            desc: "default bucket starts with isolated indexedDB bottle within quota",
            bucket: "default",
            endpoint: "indexedDB",
            write_bytes: 16,
            quota_bytes: 64,
            usage_before: 0,
            expected: Ok(16),
        },
        BottleOp {
            desc: "caches bottle shares bucket quota but isolates keys from indexedDB",
            bucket: "default",
            endpoint: "caches",
            write_bytes: 24,
            quota_bytes: 64,
            usage_before: 16,
            expected: Ok(40),
        },
        BottleOp {
            desc: "localStorage bottle write hitting exact quota boundary succeeds (usage == quota)",
            bucket: "default",
            endpoint: "localStorage",
            write_bytes: 24,
            quota_bytes: 64,
            usage_before: 40,
            expected: Ok(64),
        },
        BottleOp {
            desc: "write exceeding bucket quota fails atomically with QuotaExceededError",
            bucket: "default",
            endpoint: "indexedDB",
            write_bytes: 1,
            quota_bytes: 64,
            usage_before: 64,
            expected: Err("QuotaExceededError"),
        },
        BottleOp {
            desc: "single payload larger than total quota fails without mutating usage",
            bucket: "default",
            endpoint: "caches",
            write_bytes: 128,
            quota_bytes: 64,
            usage_before: 16,
            expected: Err("QuotaExceededError"),
        },
        BottleOp {
            desc: "zero-byte write at full quota does not exceed quota",
            bucket: "default",
            endpoint: "localStorage",
            write_bytes: 0,
            quota_bytes: 64,
            usage_before: 64,
            expected: Ok(64),
        },
        BottleOp {
            desc: "unregistered storage endpoint returns failure without mutating any bottle",
            bucket: "default",
            endpoint: "unknownEndpoint",
            write_bytes: 8,
            quota_bytes: 64,
            usage_before: 16,
            expected: Err("failure: unknown storage endpoint"),
        },
    ];

    if let Some(c) = cases.first() {
        let _ = (
            c.desc,
            c.bucket,
            c.endpoint,
            c.write_bytes,
            c.quota_bytes,
            c.usage_before,
            c.expected,
        );
        unimplemented!(
            "WHATWG Storage §4.3–§4.4 bucket/bottle/quota matrix: {} vectors",
            cases.len()
        );
    }
}

/// WHATWG Storage §4.3: Bucket eviction policy — `"best-effort"` buckets are
/// evictable as an atomic unit under storage pressure, while `"persistent"`
/// buckets are protected from automatic eviction.
#[test]
#[ignore = "spec gap: WHATWG Storage §4.3 — best-effort atomic bucket eviction & persistent protection not yet implemented"]
fn whatwg_4_3_bucket_eviction_policy_best_effort_vs_persistent() {
    #[derive(Debug)]
    struct EvictionCase {
        desc: &'static str,
        initial_mode: &'static str,
        pressure_event: &'static str,
        evicted_atomically: bool,
        surviving_bottles: &'static [&'static str],
    }

    let cases: &[EvictionCase] = &[
        EvictionCase {
            desc: "best-effort default bucket evicted as a whole unit under storage pressure",
            initial_mode: "best-effort",
            pressure_event: "storage-pressure",
            evicted_atomically: true,
            surviving_bottles: &[],
        },
        EvictionCase {
            desc: "persistent default bucket survives automatic storage pressure",
            initial_mode: "persistent",
            pressure_event: "storage-pressure",
            evicted_atomically: false,
            surviving_bottles: &["indexedDB", "caches", "localStorage"],
        },
        EvictionCase {
            desc: "best-effort bucket never partially evicted (all bottles cleared together)",
            initial_mode: "best-effort",
            pressure_event: "low-disk-watermark",
            evicted_atomically: true,
            surviving_bottles: &[],
        },
        EvictionCase {
            desc: "persistent bucket still cleared on explicit user-initiated clear",
            initial_mode: "persistent",
            pressure_event: "user-clear-site-data",
            evicted_atomically: true,
            surviving_bottles: &[],
        },
        EvictionCase {
            desc: "best-effort bucket cleared on Clear-Site-Data: \"storage\" header",
            initial_mode: "best-effort",
            pressure_event: "clear-site-data-header",
            evicted_atomically: true,
            surviving_bottles: &[],
        },
    ];

    if let Some(c) = cases.first() {
        let _ = (
            c.desc,
            c.initial_mode,
            c.pressure_event,
            c.evicted_atomically,
            c.surviving_bottles,
        );
        unimplemented!(
            "WHATWG Storage §4.3 eviction policy matrix: {} vectors",
            cases.len()
        );
    }
}

/// WHATWG Storage §5: `StorageManager` `persisted()` and `persist()` — secure
/// context requirement, permission check, mode transition, and idempotency.
#[test]
#[ignore = "spec gap: WHATWG Storage §5 — StorageManager.persisted() & persist() permission/mode transitions not yet implemented"]
fn whatwg_5_storage_manager_persisted_and_persist() {
    #[derive(Debug)]
    struct PersistCase {
        desc: &'static str,
        secure_context: bool,
        opaque_origin: bool,
        initial_mode: &'static str,
        permission_grant: bool,
        expected_persisted_before: Result<bool, &'static str>,
        expected_persist_result: Result<bool, &'static str>,
        expected_mode_after: &'static str,
    }

    let cases: &[PersistCase] = &[
        PersistCase {
            desc: "secure context, best-effort bucket, permission granted -> transitions to persistent",
            secure_context: true,
            opaque_origin: false,
            initial_mode: "best-effort",
            permission_grant: true,
            expected_persisted_before: Ok(false),
            expected_persist_result: Ok(true),
            expected_mode_after: "persistent",
        },
        PersistCase {
            desc: "secure context, best-effort bucket, permission denied -> stays best-effort",
            secure_context: true,
            opaque_origin: false,
            initial_mode: "best-effort",
            permission_grant: false,
            expected_persisted_before: Ok(false),
            expected_persist_result: Ok(false),
            expected_mode_after: "best-effort",
        },
        PersistCase {
            desc: "already persistent bucket -> persisted() and persist() both resolve true",
            secure_context: true,
            opaque_origin: false,
            initial_mode: "persistent",
            permission_grant: false,
            expected_persisted_before: Ok(true),
            expected_persist_result: Ok(true),
            expected_mode_after: "persistent",
        },
        PersistCase {
            desc: "opaque origin in secure context -> no shelf, resolves false",
            secure_context: true,
            opaque_origin: true,
            initial_mode: "best-effort",
            permission_grant: true,
            expected_persisted_before: Ok(false),
            expected_persist_result: Ok(false),
            expected_mode_after: "none",
        },
        PersistCase {
            desc: "insecure http: context -> navigator.storage unavailable ([SecureContext])",
            secure_context: false,
            opaque_origin: false,
            initial_mode: "best-effort",
            permission_grant: true,
            expected_persisted_before: Err("SecureContextRequired"),
            expected_persist_result: Err("SecureContextRequired"),
            expected_mode_after: "best-effort",
        },
    ];

    if let Some(c) = cases.first() {
        let _ = (
            c.desc,
            c.secure_context,
            c.opaque_origin,
            c.initial_mode,
            c.permission_grant,
            c.expected_persisted_before,
            c.expected_persist_result,
            c.expected_mode_after,
        );
        unimplemented!(
            "WHATWG Storage §5 StorageManager persisted/persist matrix: {} vectors",
            cases.len()
        );
    }
}

/// WHATWG Storage §5: `StorageManager.estimate()` (`StorageEstimate { usage, quota }`),
/// opaque-origin `TypeError` rejection, secure-context guard, and clear-site-data reset.
#[test]
#[ignore = "spec gap: WHATWG Storage §5 — StorageManager.estimate() & clear-site-data usage reset not yet implemented"]
fn whatwg_5_storage_manager_estimate_and_clear_site_data() {
    #[derive(Debug)]
    struct EstimateCase {
        desc: &'static str,
        secure_context: bool,
        opaque_origin: bool,
        stored_bytes: u64,
        shelf_quota: u64,
        cleared: bool,
        expected: Result<(u64, u64), &'static str>,
    }

    let cases: &[EstimateCase] = &[
        EstimateCase {
            desc: "empty shelf reports usage == 0 and non-zero quota (usage <= quota)",
            secure_context: true,
            opaque_origin: false,
            stored_bytes: 0,
            shelf_quota: 1024 * 1024,
            cleared: false,
            expected: Ok((0, 1024 * 1024)),
        },
        EstimateCase {
            desc: "populated shelf reports non-decreasing usage <= quota",
            secure_context: true,
            opaque_origin: false,
            stored_bytes: 4096,
            shelf_quota: 1024 * 1024,
            cleared: false,
            expected: Ok((4096, 1024 * 1024)),
        },
        EstimateCase {
            desc: "shelf at capacity reports usage == quota",
            secure_context: true,
            opaque_origin: false,
            stored_bytes: 65536,
            shelf_quota: 65536,
            cleared: false,
            expected: Ok((65536, 65536)),
        },
        EstimateCase {
            desc: "after Clear-Site-Data: \"storage\", estimate() resets usage to 0",
            secure_context: true,
            opaque_origin: false,
            stored_bytes: 8192,
            shelf_quota: 1024 * 1024,
            cleared: true,
            expected: Ok((0, 1024 * 1024)),
        },
        EstimateCase {
            desc: "opaque origin rejects estimate() promise with TypeError",
            secure_context: true,
            opaque_origin: true,
            stored_bytes: 0,
            shelf_quota: 0,
            cleared: false,
            expected: Err("TypeError"),
        },
        EstimateCase {
            desc: "insecure context cannot access [SecureContext] navigator.storage.estimate()",
            secure_context: false,
            opaque_origin: false,
            stored_bytes: 0,
            shelf_quota: 0,
            cleared: false,
            expected: Err("SecureContextRequired"),
        },
    ];

    if let Some(c) = cases.first() {
        let _ = (
            c.desc,
            c.secure_context,
            c.opaque_origin,
            c.stored_bytes,
            c.shelf_quota,
            c.cleared,
            c.expected,
        );
        unimplemented!(
            "WHATWG Storage §5 StorageManager.estimate() matrix: {} vectors",
            cases.len()
        );
    }
}
