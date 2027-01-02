# `ironside-updater`

Optional cryptographically verified HTTPS (`rustls`) + Ed25519 desktop auto-updater (`AppUpdater`) for Ironside.

- Isolated under `crates/extras/updater` so core `ironside-platform` and minimal mobile/embedded slices stay free of TLS/HTTP dependencies.
- Enable the `updater-https` feature (which activates `https`) to fetch signed update manifests over TLS 1.2/1.3 using `rustls` (`https` module & `HttpsUpdateTransport` are gated on `#[cfg(feature = "updater-https")]`).
