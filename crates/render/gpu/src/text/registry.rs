//! Shared thread-safe font registry synchronizing custom font bytes across text measurement
//! (`CosmicTextMeasurer`) and GPU glyph rasterization (`TextPipelineState`) (issue 35, ADR-0018 §4).

use std::sync::{Arc, Mutex, OnceLock};

use cosmic_text::FontSystem;

const BASE_FINGERPRINT: u64 = 0x434F_534D_4943_0001;

type FontRegisterCallback = Arc<dyn Fn(u64) + Send + Sync>;

struct FontRegistryInner {
    chunks: Vec<Arc<Vec<u8>>>,
    generation: u64,
    fingerprint: u64,
    listeners: Vec<FontRegisterCallback>,
}

/// Thread-safe font registry shared between layout measurers and GPU renderers.
///
/// Supports registering font bytes at any time — including asynchronously after host startup in
/// browser/wasm environments where system fonts are unavailable.
#[derive(Clone)]
pub struct SharedFontRegistry {
    inner: Arc<Mutex<FontRegistryInner>>,
}

impl SharedFontRegistry {
    /// Returns the process-wide default shared font registry.
    pub fn global() -> Self {
        static GLOBAL: OnceLock<SharedFontRegistry> = OnceLock::new();
        GLOBAL.get_or_init(Self::new).clone()
    }

    /// Creates an isolated font registry (useful for tests or per-window font sets).
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(FontRegistryInner {
                chunks: Vec::new(),
                generation: 0,
                fingerprint: BASE_FINGERPRINT,
                listeners: Vec::new(),
            })),
        }
    }

    /// Registers a listener invoked whenever new font bytes are registered (e.g., to wake hosts
    /// for relayout and redraw after asynchronous web font fetches).
    pub fn on_font_registered(&self, callback: impl Fn(u64) + Send + Sync + 'static) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.listeners.push(Arc::new(callback));
        }
    }

    /// Registers TTF/OTF/TTC font bytes into this registry and returns the new generation counter.
    pub fn register_font_bytes(&self, bytes: impl Into<Vec<u8>>) -> u64 {
        let data = Arc::new(bytes.into());
        let len = data.len() as u64;
        let (generation, listeners) = {
            let Ok(mut guard) = self.inner.lock() else {
                return 0;
            };
            guard.chunks.push(data);
            guard.generation = guard.generation.wrapping_add(1);
            guard.fingerprint = guard
                .fingerprint
                .wrapping_mul(31)
                .wrapping_add(len)
                .wrapping_add(guard.generation);
            (guard.generation, guard.listeners.clone())
        };
        for listener in listeners {
            listener(generation);
        }
        generation
    }

    pub fn generation(&self) -> u64 {
        self.inner.lock().map(|g| g.generation).unwrap_or(0)
    }

    pub fn fingerprint(&self) -> u64 {
        self.inner
            .lock()
            .map(|g| g.fingerprint)
            .unwrap_or(BASE_FINGERPRINT)
    }

    /// Synchronizes any newly registered font bytes since `synced_chunks` into `font_system`.
    /// Returns `true` when at least one new font chunk was loaded.
    pub(crate) fn sync_into(
        &self,
        font_system: &mut FontSystem,
        synced_chunks: &mut usize,
    ) -> bool {
        let pending: Vec<Arc<Vec<u8>>> = match self.inner.lock() {
            Ok(guard) if guard.chunks.len() > *synced_chunks => {
                guard.chunks[*synced_chunks..].to_vec()
            }
            _ => return false,
        };
        let count = pending.len();
        for chunk in pending {
            font_system.db_mut().load_font_data((*chunk).clone());
        }
        *synced_chunks += count;
        #[cfg(target_os = "ios")]
        if count > 0 {
            select_preferred_ios_families(font_system.db_mut());
        }
        #[cfg(target_os = "android")]
        if count > 0 {
            select_preferred_android_families(font_system.db_mut());
        }
        #[cfg(target_env = "ohos")]
        if count > 0 {
            select_preferred_harmonyos_families(font_system.db_mut());
        }
        count > 0
    }
}

impl Default for SharedFontRegistry {
    fn default() -> Self {
        Self::global()
    }
}

/// Creates a [`FontSystem`] with platform system fonts loaded, including iOS (`PingFangUI.ttc`
/// via CoreText), Android (`fonts.xml` `zh-Hans` fallback chain), and HarmonyOS
/// (`HarmonyOS_Sans_SC`) via memory-mapped `load_font_file` (zero multi-10MB heap copy).
pub(crate) fn create_font_system() -> FontSystem {
    #[cfg(target_os = "ios")]
    {
        let mut db = cosmic_text::fontdb::Database::new();
        load_ios_system_fonts(&mut db);
        FontSystem::new_with_locale_and_db("zh-Hans".to_string(), db)
    }
    #[cfg(target_os = "android")]
    {
        let mut db = cosmic_text::fontdb::Database::new();
        load_android_system_fonts(&mut db);
        FontSystem::new_with_locale_and_db("zh-Hans".to_string(), db)
    }
    #[cfg(target_env = "ohos")]
    {
        let mut db = cosmic_text::fontdb::Database::new();
        load_harmonyos_system_fonts(&mut db);
        FontSystem::new_with_locale_and_db("zh-Hans".to_string(), db)
    }
    #[cfg(target_os = "macos")]
    {
        let mut fs = FontSystem::new();
        select_preferred_macos_families(fs.db_mut());
        fs
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_env = "ohos"
    )))]
    {
        FontSystem::new()
    }
}

#[cfg(target_os = "macos")]
fn select_preferred_macos_families(db: &mut cosmic_text::fontdb::Database) {
    let mut preferred_sans: Option<String> = None;
    let mut fallback_sans: Option<String> = None;
    let mut mono_family: Option<String> = None;
    for face in db.faces() {
        for (name, _) in &face.families {
            if preferred_sans.is_none() && name == "Helvetica Neue" {
                preferred_sans = Some(name.clone());
            }
            if fallback_sans.is_none() && (name == "Helvetica" || name == "Arial") {
                fallback_sans = Some(name.clone());
            }
            if mono_family.is_none() && (name == "Menlo" || name == "SF Mono") {
                mono_family = Some(name.clone());
            }
        }
    }
    if let Some(sans) = preferred_sans.or(fallback_sans) {
        db.set_sans_serif_family(sans);
    }
    if let Some(mono) = mono_family {
        db.set_monospace_family(mono);
    }
}

#[cfg(target_os = "android")]
fn load_android_system_fonts(db: &mut cosmic_text::fontdb::Database) {
    use std::path::Path;

    let paths = super::mobile_fonts::discover_android_system_font_paths(
        Path::new("/system/fonts"),
        Some(Path::new("/system/etc/fonts.xml")),
        24,
    );
    for path in paths {
        let _ = db.load_font_file(&path);
    }
    select_preferred_android_families(db);
}

#[cfg(target_os = "android")]
fn select_preferred_android_families(db: &mut cosmic_text::fontdb::Database) {
    let mut preferred_sans: Option<String> = None;
    let mut fallback_sans: Option<String> = None;
    let mut mono_family: Option<String> = None;
    for face in db.faces() {
        for (name, _) in &face.families {
            if preferred_sans.is_none() && name == "Roboto" {
                preferred_sans = Some(name.clone());
            }
            if fallback_sans.is_none()
                && (name.contains("Noto Sans CJK SC")
                    || name.contains("Noto Sans SC")
                    || name.contains("Noto Sans CJK")
                    || name.contains("Droid Sans"))
            {
                fallback_sans = Some(name.clone());
            }
            if mono_family.is_none()
                && (name.contains("Droid Sans Mono")
                    || name.contains("Roboto Mono")
                    || name.contains("Mono")
                    || face.monospaced)
            {
                mono_family = Some(name.clone());
            }
        }
    }
    if let Some(sans) = preferred_sans.or(fallback_sans).or_else(|| {
        db.faces()
            .next()
            .and_then(|f| f.families.first().map(|(n, _)| n.clone()))
    }) {
        db.set_sans_serif_family(sans);
    }
    if let Some(mono) = mono_family {
        db.set_monospace_family(mono);
    }
}

#[cfg(target_env = "ohos")]
fn load_harmonyos_system_fonts(db: &mut cosmic_text::fontdb::Database) {
    use std::path::Path;

    let paths =
        super::mobile_fonts::discover_harmonyos_system_font_paths(Path::new("/system/fonts"), 24);
    for path in paths {
        let _ = db.load_font_file(&path);
    }
    select_preferred_harmonyos_families(db);
}

#[cfg(target_env = "ohos")]
fn select_preferred_harmonyos_families(db: &mut cosmic_text::fontdb::Database) {
    let mut preferred_sans: Option<String> = None;
    let mut fallback_sans: Option<String> = None;
    let mut mono_family: Option<String> = None;
    for face in db.faces() {
        for (name, _) in &face.families {
            if preferred_sans.is_none() && (name == "HarmonyOS Sans SC" || name == "HarmonyOS Sans")
            {
                preferred_sans = Some(name.clone());
            }
            if fallback_sans.is_none()
                && (name.contains("HarmonyOS")
                    || name.contains("Noto Sans CJK SC")
                    || name.contains("Noto Sans CJK"))
            {
                fallback_sans = Some(name.clone());
            }
            if mono_family.is_none() && (name.contains("Mono") || face.monospaced) {
                mono_family = Some(name.clone());
            }
        }
    }
    if let Some(sans) = preferred_sans.or(fallback_sans).or_else(|| {
        db.faces()
            .next()
            .and_then(|f| f.families.first().map(|(n, _)| n.clone()))
    }) {
        db.set_sans_serif_family(sans);
    }
    if let Some(mono) = mono_family {
        db.set_monospace_family(mono);
    }
}

#[cfg(any(target_os = "ios", test))]
fn collect_ios_extra_cjk_font_paths(
    dirs: &[&std::path::Path],
    primary_seen: &std::collections::BTreeSet<std::path::PathBuf>,
    limit: usize,
) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for dir in dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if primary_seen.contains(&p) {
                    continue;
                }
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.contains("PingFang") || name.contains("Heiti") || name.contains("CJK") {
                    paths.push(p);
                }
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths.truncate(limit);
    paths
}

#[cfg(target_os = "ios")]
fn load_ios_system_fonts(db: &mut cosmic_text::fontdb::Database) {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    // Resolve real font paths dynamically through CoreText so both physical iOS devices and iOS
    // Simulator runtime roots find HelveticaNeue + PingFangUI.ttc (hvgl rendered via CoreText)
    // without copying 59MB font collections into heap buffers.
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    for path in super::apple_raster::resolve_ios_system_font_paths() {
        if seen.insert(path.clone()) {
            let _ = db.load_font_file(&path);
        }
    }

    const FALLBACK_PATHS: &[&str] = &[
        "/System/Library/Fonts/Core/HelveticaNeue.ttc",
        "/System/Library/PrivateFrameworks/FontServices.framework/CorePrivate/PingFangUI.ttc",
        "/System/Library/Fonts/LanguageSupport/PingFang.ttc",
        "/System/Library/Fonts/CoreAddition/PingFang.ttc",
        "/System/Library/Fonts/Core/AppleSymbols.ttf",
        "/System/Library/Fonts/Core/Menlo.ttc",
    ];
    for path in FALLBACK_PATHS {
        let p = PathBuf::from(path);
        if p.exists() && seen.insert(p.clone()) {
            let _ = db.load_font_file(&p);
        }
    }

    let extra_paths = collect_ios_extra_cjk_font_paths(
        &[
            Path::new("/System/Library/Fonts/LanguageSupport"),
            Path::new("/System/Library/Fonts/CoreAddition"),
        ],
        &seen,
        12,
    );
    for p in extra_paths {
        let _ = db.load_font_file(&p);
    }

    select_preferred_ios_families(db);
}

#[cfg(target_os = "ios")]
fn select_preferred_ios_families(db: &mut cosmic_text::fontdb::Database) {
    let mut preferred_sans: Option<String> = None;
    let mut fallback_sans: Option<String> = None;
    let mut mono_family: Option<String> = None;
    for face in db.faces() {
        for (name, _) in &face.families {
            if preferred_sans.is_none() && (name == "Helvetica Neue" || name == "Helvetica") {
                preferred_sans = Some(name.clone());
            }
            if fallback_sans.is_none()
                && (name.contains("Heiti")
                    || name.contains("Hiragino")
                    || name.contains("PingFang")
                    || name.contains("Songti"))
            {
                fallback_sans = Some(name.clone());
            }
            if mono_family.is_none()
                && (name == "Menlo"
                    || name == "Courier"
                    || name.contains("Mono")
                    || face.monospaced)
            {
                mono_family = Some(name.clone());
            }
        }
    }
    let sans = preferred_sans.or(fallback_sans).or_else(|| {
        db.faces()
            .next()
            .and_then(|f| f.families.first().map(|(n, _)| n.clone()))
    });
    if let Some(sans) = sans {
        db.set_sans_serif_family(sans);
    }
    if let Some(mono) = mono_family {
        db.set_monospace_family(mono);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::collect_ios_extra_cjk_font_paths;

    #[test]
    fn collect_ios_extra_cjk_fonts_sorts_dedups_and_skips_primary_paths() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("ironside-ios-fonts-{nanos}"));
        fs::create_dir_all(&root).unwrap();

        // Populate > 12 unrelated font files so unsorted `.take(12)` would miss PingFang.
        for idx in 0..20 {
            fs::write(root.join(format!("00_Script_{idx:02}.ttc")), b"").unwrap();
        }
        let primary_pingfang = root.join("PingFang.ttc");
        let pingfang_sc = root.join("PingFangSC.ttc");
        let stheiti = root.join("STHeiti.ttc");
        let noto_cjk = root.join("NotoSansCJK.ttc");
        for p in [&primary_pingfang, &pingfang_sc, &stheiti, &noto_cjk] {
            fs::write(p, b"").unwrap();
        }

        let mut primary_seen = BTreeSet::new();
        primary_seen.insert(primary_pingfang.clone());

        // Passing the same directory twice also verifies deduplication.
        let found = collect_ios_extra_cjk_font_paths(&[&root, &root], &primary_seen, 12);
        assert_eq!(found, vec![noto_cjk, pingfang_sc, stheiti]);

        let _ = fs::remove_dir_all(&root);
    }
}
