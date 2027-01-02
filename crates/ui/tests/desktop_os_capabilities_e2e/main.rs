//! Zero-platform-branch desktop E2E integration tests proving a single unified business workflow
//! drives all 8 ADR-0035 native OS capability domains through [`OsCapabilityHost`] and
//! [`OsCapabilityGateway`] without any `#[cfg(target_os = ...)]` platform branching.

mod live_desktop;
mod memory_host;
mod workflow;
