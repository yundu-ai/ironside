# ironside-render-software

Pure-Rust CPU software rendering backend for Ironside powered by `tiny-skia` and `cosmic-text` (ADR-0029). Consumes `RenderScene` with frame-to-frame dirty-region partial redraws and acts as an automatic fallback when GPU initialization fails or encounters unrecoverable `DeviceLost`.
