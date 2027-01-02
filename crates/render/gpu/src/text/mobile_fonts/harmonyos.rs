//! HarmonyOS system CJK font discovery.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{has_font_extension, push_candidate, scan_extra_font_files};

const HARMONYOS_PROBES: &[&str] = &[
    "HarmonyOS_Sans_SC.ttf",
    "HarmonyOS_Sans.ttf",
    "NotoSansCJK-Regular.ttc",
    "HMOSColorEmojiCompat.ttf",
];

/// Discovers HarmonyOS system font paths in deterministic priority order with deduplication.
///
/// Priority order:
/// 1. `HarmonyOS_Sans_SC.ttf`
/// 2. `HarmonyOS_Sans.ttf`
/// 3. `NotoSansCJK-Regular.ttc`
/// 4. `HMOSColorEmojiCompat.ttf`
/// 5. Lexicographically sorted extra HarmonyOS / CJK / Emoji / Mono font files in `fonts_dir`.
pub fn discover_harmonyos_system_font_paths(fonts_dir: &Path, limit: usize) -> Vec<PathBuf> {
    if limit == 0 || !fonts_dir.is_dir() {
        return Vec::new();
    }

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();

    for probe in HARMONYOS_PROBES {
        push_candidate(fonts_dir, probe, &mut seen, &mut out);
    }

    for extra in scan_extra_font_files(fonts_dir, &seen, is_harmonyos_extra_font_name) {
        if seen.insert(extra.clone()) {
            out.push(extra);
        }
    }

    out.truncate(limit);
    out
}

fn is_harmonyos_extra_font_name(name: &str) -> bool {
    has_font_extension(name)
        && (name.contains("HarmonyOS")
            || name.contains("HMOS")
            || name.contains("CJK")
            || name.contains("Hans")
            || name.contains("Emoji")
            || name.contains("Mono"))
}
