use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{discover_android_system_font_paths, discover_harmonyos_system_font_paths};

fn make_temp_dir(prefix: &str) -> std::path::PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ironside-{prefix}-{nanos}-{seq}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn android_discovery_prioritizes_zh_hans_and_und_hans_dedups_and_sorts() {
    let root = make_temp_dir("android-fonts");
    let fonts_dir = root.join("fonts");
    fs::create_dir_all(&fonts_dir).unwrap();

    let files = [
        "Roboto-Regular.ttf",
        "VendorSC-Regular.ttf",
        "VendorSC-Serif.ttf",
        "UndHans-Regular.ttf",
        "NotoSansCJK-Regular.ttc",
        "NotoSansSymbols-Regular-Subsetted.ttf",
        "NotoSansSymbols-Regular-Subsetted2.ttf",
        "NotoSansSymbols-Regular.ttf",
        "NotoColorEmoji.ttf",
        "HnEmoji.ttf",
        "DroidSansFallback.ttf",
        "JapanOnly.ttf",
        "ZetaExtraCJK.ttc",
        "AlphaExtraCJK.ttc",
        "IgnoredScript.ttf",
    ];
    for f in files {
        fs::write(fonts_dir.join(f), b"font").unwrap();
    }

    let xml_path = root.join("fonts.xml");
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<familyset version="23">
    <!-- <family lang="zh-Hans"><font>CommentedOut.ttf</font></family> -->
    <family lang="ja">
        <font weight="400" style="normal">JapanOnly.ttf</font>
    </family>
    <family lang="und-Hans">
        <font weight="400" style="normal">UndHans-Regular.ttf</font>
    </family>
    <family lang="zh-Hans">
        <font weight="400" style="normal" fallbackFor="serif">VendorSC-Serif.ttf</font>
        <font weight="400" style="normal" index="2">VendorSC-Regular.ttf
            <axis tag="wght" stylevalue="400" />
        </font>
        <font weight="400" style="normal">VendorSC-Regular.ttf</font>
        <font weight="400" style="normal">MissingFont.ttf</font>
        <font weight="400" style="normal">../Escape.ttf</font>
    </family>
</familyset>
"#;
    fs::write(&xml_path, xml).unwrap();

    let discovered = discover_android_system_font_paths(&fonts_dir, Some(&xml_path), 16);
    let names: Vec<&str> = discovered
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap())
        .collect();

    assert_eq!(
        names,
        vec![
            "Roboto-Regular.ttf",
            "VendorSC-Regular.ttf",
            "VendorSC-Serif.ttf",
            "UndHans-Regular.ttf",
            "NotoSansCJK-Regular.ttc",
            "NotoSansSymbols-Regular-Subsetted.ttf",
            "NotoSansSymbols-Regular-Subsetted2.ttf",
            "DroidSansFallback.ttf",
            "AlphaExtraCJK.ttc",
            "NotoSansSymbols-Regular.ttf",
            "ZetaExtraCJK.ttc",
        ]
    );

    let limited = discover_android_system_font_paths(&fonts_dir, Some(&xml_path), 3);
    assert_eq!(limited.len(), 3);
    assert_eq!(limited[1].file_name().unwrap(), "VendorSC-Regular.ttf");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn android_discovery_handles_missing_xml_and_missing_dir_gracefully() {
    let root = make_temp_dir("android-missing");
    let missing_dir = root.join("nonexistent");
    assert!(discover_android_system_font_paths(&missing_dir, None, 10).is_empty());

    let fonts_dir = root.join("fonts");
    fs::create_dir_all(&fonts_dir).unwrap();
    fs::write(fonts_dir.join("DroidSansFallback.ttf"), b"font").unwrap();
    fs::write(fonts_dir.join("NotoSansCJK-Regular.ttc"), b"font").unwrap();

    let missing_xml = root.join("no-fonts.xml");
    let found = discover_android_system_font_paths(&fonts_dir, Some(&missing_xml), 10);
    let names: Vec<&str> = found
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["NotoSansCJK-Regular.ttc", "DroidSansFallback.ttf"]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn harmonyos_discovery_prioritizes_harmony_sans_sc_sorts_dedups_and_tolerates_missing() {
    let root = make_temp_dir("ohos-fonts");
    assert!(discover_harmonyos_system_font_paths(&root.join("missing"), 8).is_empty());

    let fonts_dir = root.join("fonts");
    fs::create_dir_all(&fonts_dir).unwrap();
    for f in [
        "HMOSColorEmojiCompat.ttf",
        "NotoSansCJK-Regular.ttc",
        "HarmonyOS_Sans.ttf",
        "HarmonyOS_Sans_SC.ttf",
        "HarmonyOS_Sans_TC.ttf",
        "HarmonyOS_Sans_Condensed.ttf",
        "Unrelated.ttf",
    ] {
        fs::write(fonts_dir.join(f), b"font").unwrap();
    }

    let found = discover_harmonyos_system_font_paths(&fonts_dir, 10);
    let names: Vec<&str> = found
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec![
            "HarmonyOS_Sans_SC.ttf",
            "HarmonyOS_Sans.ttf",
            "NotoSansCJK-Regular.ttc",
            "HMOSColorEmojiCompat.ttf",
            "HarmonyOS_Sans_Condensed.ttf",
            "HarmonyOS_Sans_TC.ttf",
        ]
    );
    assert!(discover_harmonyos_system_font_paths(&fonts_dir, 0).is_empty());

    let _ = fs::remove_dir_all(&root);
}
