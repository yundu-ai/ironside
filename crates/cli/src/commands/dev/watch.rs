//! Zero-dependency 150ms-debounced workspace file watcher for `is dev --qr`
//! (ADR-0042 / ADR-0053).
//!
//! Classifies changed paths honestly into:
//! - Level 1 external asset / theme-token / i18n hot reload (`<= 50ms`, no child app restart), or
//! - Incremental Rust rebuild + `Action Log` state-preserving restart.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Default debounce window coalescing rapid multi-file editor saves.
pub const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(150);

const IGNORED_DIRS: &[&str] = &[
    "target",
    ".git",
    ".scratch",
    "node_modules",
    "DerivedData",
    "Pods",
    "build",
    "dist",
    ".idea",
    ".vscode",
];

const ASSET_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "svg", "json", "toml", "ttf", "otf",
];

/// Classified reload action emitted after the debounce window settles (ADR-0053).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadKind {
    /// External asset, theme-token, or i18n files changed: Level 1 hot reload without restarting
    /// the child business process.
    Level1AssetHotReload(Vec<PathBuf>),
    /// Rust source or Cargo manifest files changed: incremental rebuild and `Action Log`
    /// state-preserving restart.
    IncrementalRebuild(Vec<PathBuf>),
}

/// Polling + debounced workspace watcher with built-in build/temp directory filtering.
pub struct WorkspaceWatcher {
    root: PathBuf,
    debounce: Duration,
    known_mtimes: HashMap<PathBuf, SystemTime>,
    pending_changes: Vec<PathBuf>,
    last_change_at: Option<Instant>,
}

impl WorkspaceWatcher {
    pub fn new(root: PathBuf, debounce: Duration) -> Self {
        let mut known_mtimes = HashMap::new();
        scan_dir(&root, &root, &mut known_mtimes);
        Self {
            root,
            debounce,
            known_mtimes,
            pending_changes: Vec::new(),
            last_change_at: None,
        }
    }

    /// Polls the filesystem once and returns a debounced [`ReloadKind`] once changes have been
    /// quiet for at least `self.debounce`.
    pub fn poll(&mut self, now: Instant) -> Option<ReloadKind> {
        let mut current = HashMap::new();
        scan_dir(&self.root, &self.root, &mut current);

        let mut changed_now = Vec::new();
        for (path, mtime) in &current {
            match self.known_mtimes.get(path) {
                Some(prev) if prev == mtime => {}
                _ => changed_now.push(path.clone()),
            }
        }
        for path in self.known_mtimes.keys() {
            if !current.contains_key(path) {
                changed_now.push(path.clone());
            }
        }
        self.known_mtimes = current;

        if !changed_now.is_empty() {
            for p in changed_now {
                if !self.pending_changes.contains(&p) {
                    self.pending_changes.push(p);
                }
            }
            self.last_change_at = Some(now);
            return None;
        }

        if let Some(since) = self.last_change_at
            && now.saturating_duration_since(since) >= self.debounce
            && !self.pending_changes.is_empty()
        {
            let mut paths = std::mem::take(&mut self.pending_changes);
            paths.sort();
            self.last_change_at = None;
            return Some(classify_changes(paths));
        }

        None
    }
}

/// Classifies a settled batch of changed relative paths into a [`ReloadKind`].
pub fn classify_changes(paths: Vec<PathBuf>) -> ReloadKind {
    let all_assets = !paths.is_empty() && paths.iter().all(|p| is_asset_or_token_file(p));
    if all_assets {
        ReloadKind::Level1AssetHotReload(paths)
    } else {
        ReloadKind::IncrementalRebuild(paths)
    }
}

fn is_asset_or_token_file(path: &Path) -> bool {
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "Cargo.toml" || n == "Cargo.lock")
    {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ASSET_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

fn scan_dir(root: &Path, dir: &Path, out: &mut HashMap<PathBuf, SystemTime>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if name_str.starts_with('.') || IGNORED_DIRS.contains(&name_str.as_ref()) {
                continue;
            }
            scan_dir(root, &path, out);
        } else if ft.is_file()
            && let Ok(meta) = entry.metadata()
            && let Ok(mtime) = meta.modified()
        {
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            out.insert(rel, mtime);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_ignores_build_dirs_debounces_150ms_and_classifies_honest_reload_modes() {
        let root = std::env::temp_dir().join(format!("ironside-watch-t04-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();

        let mut watcher = WorkspaceWatcher::new(root.clone(), DEFAULT_DEBOUNCE);
        let t0 = Instant::now();
        // Changes under target/ must be ignored.
        fs::write(root.join("target/tmp.bin"), "ignored").unwrap();
        assert!(watcher.poll(t0).is_none());
        assert!(watcher.poll(t0 + Duration::from_millis(200)).is_none());

        // Asset-only change triggers Level 1 asset hot reload after 150ms debounce.
        fs::write(root.join("assets/theme.json"), "{}").unwrap();
        assert!(watcher.poll(t0 + Duration::from_millis(250)).is_none());
        assert!(watcher.poll(t0 + Duration::from_millis(320)).is_none());
        let reload = watcher
            .poll(t0 + Duration::from_millis(420))
            .expect("settled after 150ms");
        assert!(matches!(reload, ReloadKind::Level1AssetHotReload(_)));

        // Rust source, Cargo manifests, and mixed batches always trigger IncrementalRebuild.
        assert!(matches!(
            classify_changes(vec![PathBuf::from("src/app.rs")]),
            ReloadKind::IncrementalRebuild(_)
        ));
        assert!(matches!(
            classify_changes(vec![PathBuf::from("Cargo.toml")]),
            ReloadKind::IncrementalRebuild(_)
        ));
        assert!(matches!(
            classify_changes(vec![
                PathBuf::from("assets/theme.json"),
                PathBuf::from("src/view.rs"),
            ]),
            ReloadKind::IncrementalRebuild(_)
        ));

        let _ = fs::remove_dir_all(&root);
    }
}
