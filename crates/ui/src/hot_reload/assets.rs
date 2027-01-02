//! Level 1 development hot reload coordinator pushing theme tokens, i18n bundles, and
//! vector/image asset updates into reactive [`Signal`]s within `<= 50ms`.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ironside_core::i18n::{I18nBundle, LocaleId};
use ironside_core::theme::ThemeTokens;
use ironside_reactivity::{ReadSignal, Signal, signal, split_signal};

use super::parsers::{
    AssetPayload, merge_bundle, parse_i18n_json, parse_theme_tokens_json, validate_asset_payload,
};
use super::watcher::{DEFAULT_POLL_INTERVAL, FileStamp, clamp_poll_interval, read_if_changed};

/// Category of external development asset watched by [`AssetHotReloader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetKind {
    ThemeTokens,
    I18nCatalog,
    VectorOrImage,
}

/// Structured non-fatal diagnostic emitted when a watched asset fails to read or parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotReloadError {
    pub path: PathBuf,
    pub kind: AssetKind,
    pub code: String,
    pub message: String,
    pub revision: u64,
}

impl HotReloadError {
    fn new(
        path: PathBuf,
        kind: AssetKind,
        code: impl Into<String>,
        message: impl Into<String>,
        revision: u64,
    ) -> Self {
        Self {
            path,
            kind,
            code: code.into(),
            message: message.into(),
            revision,
        }
    }
}

impl fmt::Display for HotReloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "hot-reload error [{}] ({:?} @ {}): {}",
            self.code,
            self.kind,
            self.path.display(),
            self.message
        )
    }
}

impl std::error::Error for HotReloadError {}

/// Single asset snapshot stored inside [`AssetRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetEntry {
    pub name: String,
    pub path: PathBuf,
    pub payload: AssetPayload,
    pub revision: u64,
    pub content_hash: u64,
}

/// Immutable snapshot of all loaded vector/image assets exposed via a reactive [`Signal`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetRegistry {
    revision: u64,
    entries: BTreeMap<String, AssetEntry>,
}

impl AssetRegistry {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn get(&self, name: &str) -> Option<&AssetEntry> {
        self.entries.get(name)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Outcome returned by a single [`AssetHotReloader::poll_once`] pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollSummary {
    pub theme_updated: bool,
    pub i18n_updated: bool,
    pub updated_assets: Vec<String>,
    pub errors: Vec<HotReloadError>,
    pub elapsed: Duration,
}

impl PollSummary {
    pub fn has_updates(&self) -> bool {
        self.theme_updated || self.i18n_updated || !self.updated_assets.is_empty()
    }
}

#[derive(Debug, Clone)]
struct WatchedTheme {
    path: PathBuf,
    last_seen: Option<FileStamp>,
}

#[derive(Debug, Clone)]
struct WatchedI18n {
    path: PathBuf,
    default_locale: Option<LocaleId>,
    last_seen: Option<FileStamp>,
    last_good: Option<I18nBundle>,
}

#[derive(Debug, Clone)]
struct WatchedAsset {
    name: String,
    path: PathBuf,
    last_seen: Option<FileStamp>,
}

/// Level 1 hot reloader pushing validated theme, i18n, and asset changes into reactive `Signal`s.
pub struct AssetHotReloader {
    poll_interval: Duration,
    sync_global_theme: bool,
    theme_signal: Signal<ThemeTokens>,
    i18n_signal: Signal<I18nBundle>,
    assets_signal: Signal<AssetRegistry>,
    revision_signal: Signal<u64>,
    last_error_signal: Signal<Option<HotReloadError>>,
    theme_watch: Option<WatchedTheme>,
    i18n_watches: Vec<WatchedI18n>,
    asset_watches: Vec<WatchedAsset>,
    diagnostics: Vec<HotReloadError>,
}

impl AssetHotReloader {
    pub fn new() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
            sync_global_theme: true,
            theme_signal: signal(ThemeTokens::default()),
            i18n_signal: signal(I18nBundle::new()),
            assets_signal: signal(AssetRegistry::default()),
            revision_signal: signal(0),
            last_error_signal: signal(None),
            theme_watch: None,
            i18n_watches: Vec::new(),
            asset_watches: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Configures the polling interval (clamped to `1ms..=50ms` to stay inside the 50ms budget).
    pub fn with_poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = clamp_poll_interval(interval);
        self
    }

    /// Controls whether theme reloads also update `ironside_widget::theme::set_custom_theme`.
    pub fn with_sync_global_theme(mut self, enabled: bool) -> Self {
        self.sync_global_theme = enabled;
        self
    }

    pub fn with_initial_theme(self, tokens: ThemeTokens) -> Self {
        self.theme_signal.set(tokens);
        self
    }

    pub fn with_initial_i18n(self, bundle: I18nBundle) -> Self {
        self.i18n_signal.set(bundle);
        self
    }

    pub fn poll_interval(&self) -> Duration {
        self.poll_interval
    }

    pub fn theme_signal(&self) -> ReadSignal<ThemeTokens> {
        split_signal(self.theme_signal).0
    }

    pub fn i18n_signal(&self) -> ReadSignal<I18nBundle> {
        split_signal(self.i18n_signal).0
    }

    pub fn assets_signal(&self) -> ReadSignal<AssetRegistry> {
        split_signal(self.assets_signal).0
    }

    pub fn asset_revision_signal(&self) -> ReadSignal<u64> {
        split_signal(self.revision_signal).0
    }

    pub fn last_error_signal(&self) -> ReadSignal<Option<HotReloadError>> {
        split_signal(self.last_error_signal).0
    }

    pub fn diagnostics(&self) -> &[HotReloadError] {
        &self.diagnostics
    }

    /// Registers a theme token JSON file and immediately attempts an initial load.
    pub fn watch_theme_file(&mut self, path: impl Into<PathBuf>) -> Result<(), HotReloadError> {
        self.theme_watch = Some(WatchedTheme {
            path: path.into(),
            last_seen: None,
        });
        let summary = self.poll_once();
        match summary.errors.into_iter().last() {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Registers an i18n JSON catalog or multi-locale bundle file and performs an initial load.
    pub fn watch_i18n_file(
        &mut self,
        default_locale: Option<LocaleId>,
        path: impl Into<PathBuf>,
    ) -> Result<(), HotReloadError> {
        let path = path.into();
        self.i18n_watches.push(WatchedI18n {
            path: path.clone(),
            default_locale,
            last_seen: None,
            last_good: None,
        });
        let summary = self.poll_once();
        match summary.errors.into_iter().find(|e| e.path == path) {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Registers a vector (`.svg`) or raster image asset file and performs an initial load.
    pub fn watch_asset_file(
        &mut self,
        name: impl Into<String>,
        path: impl Into<PathBuf>,
    ) -> Result<(), HotReloadError> {
        let path = path.into();
        self.asset_watches.push(WatchedAsset {
            name: name.into(),
            path: path.clone(),
            last_seen: None,
        });
        let summary = self.poll_once();
        match summary.errors.into_iter().find(|e| e.path == path) {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Returns all currently watched file paths (useful to spawn a [`super::FilePollWatcher`]).
    pub fn watched_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        if let Some(theme) = &self.theme_watch {
            paths.push(theme.path.clone());
        }
        paths.extend(self.i18n_watches.iter().map(|w| w.path.clone()));
        paths.extend(self.asset_watches.iter().map(|w| w.path.clone()));
        paths
    }

    /// Polls all watched files once, updating reactive `Signal`s on valid changes and isolating
    /// read/parse failures without panicking or discarding last-known-good state.
    pub fn poll_once(&mut self) -> PollSummary {
        let started = Instant::now();
        let mut summary = PollSummary {
            theme_updated: false,
            i18n_updated: false,
            updated_assets: Vec::new(),
            errors: Vec::new(),
            elapsed: Duration::ZERO,
        };

        self.poll_theme(&mut summary);
        self.poll_i18n(&mut summary);
        self.poll_assets(&mut summary);

        if summary.has_updates() {
            let next_rev = self.revision_signal.get().saturating_add(1);
            self.revision_signal.set(next_rev);
            if summary.errors.is_empty() {
                self.last_error_signal.set(None);
            }
        }
        if let Some(last_err) = summary.errors.last().cloned() {
            self.last_error_signal.set(Some(last_err));
        }

        summary.elapsed = started.elapsed();
        summary
    }

    fn record_error(&mut self, summary: &mut PollSummary, err: HotReloadError) {
        self.diagnostics.push(err.clone());
        summary.errors.push(err);
    }

    fn poll_theme(&mut self, summary: &mut PollSummary) {
        let Some(watch) = self.theme_watch.as_ref() else {
            return;
        };
        let path = watch.path.clone();
        let prev = watch.last_seen.clone();
        let rev = self.revision_signal.get();
        match read_if_changed(&path, prev.as_ref()) {
            Ok(None) => {}
            Ok(Some((bytes, stamp))) => {
                let current_tokens = self.theme_signal.get();
                if let Some(w) = self.theme_watch.as_mut() {
                    w.last_seen = Some(stamp);
                }
                match parse_theme_tokens_json(&bytes, current_tokens) {
                    Ok(tokens) => {
                        self.theme_signal.set(tokens);
                        if self.sync_global_theme {
                            ironside_widget::theme::set_custom_theme(tokens);
                        }
                        summary.theme_updated = true;
                    }
                    Err(msg) => self.record_error(
                        summary,
                        HotReloadError::new(
                            path,
                            AssetKind::ThemeTokens,
                            "theme_parse_error",
                            msg,
                            rev,
                        ),
                    ),
                }
            }
            Err(io_msg) => self.record_error(
                summary,
                HotReloadError::new(path, AssetKind::ThemeTokens, "io_error", io_msg, rev),
            ),
        }
    }

    fn poll_i18n(&mut self, summary: &mut PollSummary) {
        let mut any_changed = false;
        let mut pending_errors = Vec::new();
        let rev = self.revision_signal.get();

        for watch in &mut self.i18n_watches {
            match read_if_changed(&watch.path, watch.last_seen.as_ref()) {
                Ok(None) => {}
                Ok(Some((bytes, stamp))) => {
                    watch.last_seen = Some(stamp);
                    match parse_i18n_json(&bytes, watch.default_locale.as_ref()) {
                        Ok(parsed) => {
                            watch.last_good = Some(parsed);
                            any_changed = true;
                        }
                        Err(msg) => pending_errors.push(HotReloadError::new(
                            watch.path.clone(),
                            AssetKind::I18nCatalog,
                            "i18n_parse_error",
                            msg,
                            rev,
                        )),
                    }
                }
                Err(io_msg) => pending_errors.push(HotReloadError::new(
                    watch.path.clone(),
                    AssetKind::I18nCatalog,
                    "io_error",
                    io_msg,
                    rev,
                )),
            }
        }

        for err in pending_errors {
            self.record_error(summary, err);
        }

        if any_changed {
            let mut merged = I18nBundle::new();
            let mut saw_fallback = false;
            for watch in &self.i18n_watches {
                if let Some(bundle) = &watch.last_good {
                    if !saw_fallback {
                        merged = merged.with_fallback(bundle.fallback_locale().clone());
                        saw_fallback = true;
                    }
                    merge_bundle(&mut merged, bundle);
                }
            }
            self.i18n_signal.set(merged);
            summary.i18n_updated = true;
        }
    }

    fn poll_assets(&mut self, summary: &mut PollSummary) {
        let mut registry = self.assets_signal.get();
        let mut pending_errors = Vec::new();
        let mut any_changed = false;
        let rev = self.revision_signal.get();

        for watch in &mut self.asset_watches {
            match read_if_changed(&watch.path, watch.last_seen.as_ref()) {
                Ok(None) => {}
                Ok(Some((bytes, stamp))) => {
                    let hash = stamp.content_hash;
                    watch.last_seen = Some(stamp);
                    match validate_asset_payload(&watch.path, bytes, hash) {
                        Ok(payload) => {
                            registry.revision = registry.revision.saturating_add(1);
                            registry.entries.insert(
                                watch.name.clone(),
                                AssetEntry {
                                    name: watch.name.clone(),
                                    path: watch.path.clone(),
                                    payload,
                                    revision: registry.revision,
                                    content_hash: hash,
                                },
                            );
                            summary.updated_assets.push(watch.name.clone());
                            any_changed = true;
                        }
                        Err(msg) => pending_errors.push(HotReloadError::new(
                            watch.path.clone(),
                            AssetKind::VectorOrImage,
                            "asset_validation_error",
                            msg,
                            rev,
                        )),
                    }
                }
                Err(io_msg) => pending_errors.push(HotReloadError::new(
                    watch.path.clone(),
                    AssetKind::VectorOrImage,
                    "io_error",
                    io_msg,
                    rev,
                )),
            }
        }

        for err in pending_errors {
            self.record_error(summary, err);
        }

        if any_changed {
            self.assets_signal.set(registry);
        }
    }
}

impl Default for AssetHotReloader {
    fn default() -> Self {
        Self::new()
    }
}
