//! WHATWG File System Living Standard conformance tests.
//!
//! Specification: <https://fs.spec.whatwg.org/>
//!
//! - [`active`]: active conformance tests exercising shipped Ironside file capability,
//!   permission state machine, gateway approval governance, and desktop file dialog APIs.
//! - [`handles`]: WPT-grade `#[ignore]` spec-gap vectors for §2.1 valid file name rules,
//!   §2.2 `FileSystemHandle`, §2.3 `FileSystemFileHandle`, and §2.4 `FileSystemDirectoryHandle`.
//! - [`writable`]: WPT-grade `#[ignore]` spec-gap vectors for §2.5 `FileSystemWritableFileStream`,
//!   §2.6 `FileSystemSyncAccessHandle`, and §3 `StorageManager.getDirectory()` OPFS isolation.

mod active;
mod handles;
mod writable;
