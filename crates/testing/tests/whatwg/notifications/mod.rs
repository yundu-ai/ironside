//! WHATWG Notifications API Living Standard conformance tests.
//!
//! Specification: <https://notifications.spec.whatwg.org/>
//!
//! Active tests (`active.rs`) exercise real shipped Ironside production notification APIs:
//! - `ironside_core::os_capabilities` (`CAP_NOTIFICATION_SEND`, `OsPermission::Notifications`,
//!   `MemoryOsCapabilities::{notification_send, notification_cancel, notification_request_push_token}`,
//!   input validation, permission state machine, and error injection)
//! - `ironside_kernel::os_capabilities::OsCapabilityGateway` (Default-Deny, Human direct dispatch,
//!   Agent approval gating, and ActionLog audit records)
//! - `ironside_platform::desktop_services::notify` (`NotificationSpec`, `NotificationAction`,
//!   `effective_sound()`, `resolve_macos_notification_identifier()`, activation & close handler
//!   dispatch, empty-payload validation, and macOS/Linux/Windows payload encoders)
//!
//! Unimplemented WHATWG browser Notifications API rules (§2 Notifications & §3 `Notification`
//! constructor validation, §2.2 permission model, §2.5–§2.8 show/replace/close lifecycle events,
//! and `ServiceWorkerRegistration.showNotification` / `getNotifications` persistent filtering)
//! are tracked in `lifecycle.rs` as Option A `#[ignore = "spec gap: ..."]` WPT-grade tables.

mod active;
mod lifecycle;
