//! Deterministic memory-mapped system CJK font discovery for Android and HarmonyOS (ADR-0028).
//!
//! Avoids copying multi-10MB CJK font collections into heap buffers by resolving concrete on-disk
//! paths for `fontdb::Database::load_font_file`, honoring Android `fonts.xml` `zh-Hans`/`und-Hans`
//! fallback chains and HarmonyOS `HarmonyOS_Sans_SC` priority order.

#[cfg(any(target_os = "android", test))]
mod android;
#[cfg(any(target_env = "ohos", test))]
mod harmonyos;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

#[cfg(any(target_os = "android", test))]
pub use android::discover_android_system_font_paths;
#[cfg(any(target_env = "ohos", test))]
pub use harmonyos::discover_harmonyos_system_font_paths;

fn push_candidate(
    fonts_dir: &Path,
    rel_name: &str,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) {
    let trimmed = rel_name.trim();
    if trimmed.is_empty() {
        return;
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return;
    }
    let path = fonts_dir.join(rel);
    if path.is_file() && seen.insert(path.clone()) {
        out.push(path);
    }
}

fn has_font_extension(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc")
}

fn scan_extra_font_files(
    fonts_dir: &Path,
    seen: &BTreeSet<PathBuf>,
    predicate: fn(&str) -> bool,
) -> Vec<PathBuf> {
    let mut extras = Vec::new();
    let Ok(entries) = std::fs::read_dir(fonts_dir) else {
        return extras;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if seen.contains(&path) || !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if predicate(name) {
            extras.push(path);
        }
    }
    extras.sort();
    extras.dedup();
    extras
}
