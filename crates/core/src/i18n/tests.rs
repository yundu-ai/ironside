use super::*;

const BOUNDARY_COUNTS: [i64; 13] = [0, 1, 2, 3, 4, 5, 11, 12, 14, 21, 22, 100, 102];

#[test]
fn locale_id_normalizes_bcp47_and_detects_rtl_and_fallback_chain() {
    let zh_cn = LocaleId::new("zh_cn");
    assert_eq!(zh_cn.as_str(), "zh-CN");
    assert_eq!(zh_cn.language(), "zh");
    assert_eq!(zh_cn.region(), Some("CN"));
    assert!(!zh_cn.is_rtl());
    assert_eq!(
        zh_cn.fallback_chain(),
        vec![
            LocaleId::new("zh-CN"),
            LocaleId::new("zh"),
            LocaleId::new("en")
        ]
    );

    let zh_hans = LocaleId::new("ZH-hans-cn");
    assert_eq!(zh_hans.as_str(), "zh-Hans-CN");
    assert_eq!(zh_hans.region(), Some("CN"));

    for tag in ["ar", "ar-SA", "he-IL", "fa-IR", "ur-PK"] {
        assert!(LocaleId::new(tag).is_rtl(), "{tag} should be RTL");
    }
    assert!(!LocaleId::new("en-US").is_rtl());
}

#[test]
fn bundle_resolves_fallback_interpolation_and_legacy_three_category_plurals() {
    let en = MessageCatalog::new("en")
        .with_message("greeting", "Hello, {name}!")
        .with_message("only_en", "Fallback value")
        .with_plural("items", Some("No items"), Some("1 item"), "{count} items");
    let zh = MessageCatalog::new("zh")
        .with_message("greeting", "你好，{name}！")
        .with_plural("items", Some("暂无项目"), None, "{count} 个项目");
    let zh_cn = MessageCatalog::new("zh-CN").with_message("save", "保存");

    let bundle = I18nBundle::new()
        .with_catalog(en)
        .with_catalog(zh)
        .with_catalog(zh_cn);

    let loc_zh_cn = LocaleId::new("zh-CN");
    let loc_en = LocaleId::new("en");

    assert_eq!(bundle.t(&loc_zh_cn, "save"), "保存");
    assert_eq!(
        bundle.t_args(&loc_zh_cn, "greeting", &[("name", "Ironside")]),
        "你好，Ironside！"
    );
    assert_eq!(bundle.t(&loc_zh_cn, "only_en"), "Fallback value");
    assert_eq!(bundle.t(&loc_zh_cn, "missing.key"), "missing.key");

    assert_eq!(bundle.t_plural(&loc_en, "items", 0), "No items");
    assert_eq!(bundle.t_plural(&loc_en, "items", 1), "1 item");
    assert_eq!(bundle.t_plural(&loc_en, "items", 5), "5 items");

    assert_eq!(bundle.t_plural(&loc_zh_cn, "items", 0), "暂无项目");
    assert_eq!(bundle.t_plural(&loc_zh_cn, "items", 1), "1 个项目");
    assert_eq!(bundle.t_plural(&loc_zh_cn, "items", 42), "42 个项目");

    assert_eq!(PluralCategory::for_count(0), PluralCategory::Zero);
    assert_eq!(PluralCategory::for_count(1), PluralCategory::One);
    assert_eq!(PluralCategory::for_count(-1), PluralCategory::One);
    assert_eq!(PluralCategory::for_count(2), PluralCategory::Other);
}

#[test]
fn cldr_plurals_english_and_german_boundary_counts() {
    use PluralCategory::*;
    let expected = [
        Other, One, Other, Other, Other, Other, Other, Other, Other, Other, Other, Other, Other,
    ];
    for tag in ["en", "en-US", "de", "de-DE"] {
        let locale = LocaleId::new(tag);
        let actual: Vec<_> = BOUNDARY_COUNTS
            .into_iter()
            .map(|c| PluralCategory::for_locale(&locale, c))
            .collect();
        assert_eq!(actual, expected, "unexpected CLDR categories for {tag}");
    }
}

#[test]
fn cldr_plurals_chinese_japanese_korean_boundary_counts() {
    use PluralCategory::*;
    let expected = [Other; 13];
    for tag in ["zh", "zh-Hans-CN", "ja", "ja-JP", "ko", "ko-KR"] {
        let locale = LocaleId::new(tag);
        let actual: Vec<_> = BOUNDARY_COUNTS
            .into_iter()
            .map(|c| PluralCategory::for_locale(&locale, c))
            .collect();
        assert_eq!(actual, expected, "unexpected CLDR categories for {tag}");
    }
}

#[test]
fn cldr_plurals_french_boundary_counts() {
    use PluralCategory::*;
    let expected = [
        One, One, Other, Other, Other, Other, Other, Other, Other, Other, Other, Other, Other,
    ];
    for tag in ["fr", "fr-FR", "fr-CA"] {
        let locale = LocaleId::new(tag);
        let actual: Vec<_> = BOUNDARY_COUNTS
            .into_iter()
            .map(|c| PluralCategory::for_locale(&locale, c))
            .collect();
        assert_eq!(actual, expected, "unexpected CLDR categories for {tag}");
        assert_eq!(PluralCategory::for_locale(&locale, 1_000_000), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 2_000_000), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 1_000_001), Other);
    }
}

#[test]
fn cldr_plurals_russian_and_ukrainian_boundary_counts() {
    use PluralCategory::*;
    let expected = [
        Many, One, Few, Few, Few, Many, Many, Many, Many, One, Few, Many, Few,
    ];
    for tag in ["ru", "ru-RU", "uk", "uk-UA"] {
        let locale = LocaleId::new(tag);
        let actual: Vec<_> = BOUNDARY_COUNTS
            .into_iter()
            .map(|c| PluralCategory::for_locale(&locale, c))
            .collect();
        assert_eq!(actual, expected, "unexpected CLDR categories for {tag}");
        assert_eq!(PluralCategory::for_locale(&locale, 111), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 112), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 114), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 121), One);
    }
}

#[test]
fn cldr_plurals_polish_boundary_counts() {
    use PluralCategory::*;
    let expected = [
        Many, One, Few, Few, Few, Many, Many, Many, Many, Many, Few, Many, Few,
    ];
    for tag in ["pl", "pl-PL"] {
        let locale = LocaleId::new(tag);
        let actual: Vec<_> = BOUNDARY_COUNTS
            .into_iter()
            .map(|c| PluralCategory::for_locale(&locale, c))
            .collect();
        assert_eq!(actual, expected, "unexpected CLDR categories for {tag}");
        assert_eq!(PluralCategory::for_locale(&locale, 111), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 121), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 122), Few);
    }
}

#[test]
fn cldr_plurals_arabic_six_category_boundary_counts() {
    use PluralCategory::*;
    let expected = [
        Zero, One, Two, Few, Few, Few, Many, Many, Many, Many, Many, Other, Other,
    ];
    for tag in ["ar", "ar-SA", "ar-EG"] {
        let locale = LocaleId::new(tag);
        let actual: Vec<_> = BOUNDARY_COUNTS
            .into_iter()
            .map(|c| PluralCategory::for_locale(&locale, c))
            .collect();
        assert_eq!(actual, expected, "unexpected CLDR categories for {tag}");
        assert_eq!(PluralCategory::for_locale(&locale, 10), Few);
        assert_eq!(PluralCategory::for_locale(&locale, 99), Many);
        assert_eq!(PluralCategory::for_locale(&locale, 101), Other);
        assert_eq!(PluralCategory::for_locale(&locale, 103), Few);
        assert_eq!(PluralCategory::for_locale(&locale, 111), Many);
    }
}

#[test]
fn cldr_plurals_handle_negative_and_i64_min_without_panic() {
    let en = LocaleId::new("en");
    let ru = LocaleId::new("ru");
    let ar = LocaleId::new("ar");
    let pl = LocaleId::new("pl");

    assert_eq!(PluralCategory::for_locale(&en, -1), PluralCategory::One);
    assert_eq!(PluralCategory::for_locale(&en, -2), PluralCategory::Other);
    assert_eq!(PluralCategory::for_locale(&ru, -21), PluralCategory::One);
    assert_eq!(PluralCategory::for_locale(&ru, -22), PluralCategory::Few);
    assert_eq!(PluralCategory::for_locale(&pl, -21), PluralCategory::Many);
    assert_eq!(PluralCategory::for_locale(&ar, -2), PluralCategory::Two);
    assert_eq!(PluralCategory::for_locale(&ar, -100), PluralCategory::Other);

    // i64::MIN has unsigned_abs ending in 08 -> mod10 == 8, mod100 == 8.
    assert_eq!(
        PluralCategory::for_locale(&en, i64::MIN),
        PluralCategory::Other
    );
    assert_eq!(
        PluralCategory::for_locale(&ru, i64::MIN),
        PluralCategory::Many
    );
    assert_eq!(
        PluralCategory::for_locale(&pl, i64::MIN),
        PluralCategory::Many
    );
    assert_eq!(
        PluralCategory::for_locale(&ar, i64::MIN),
        PluralCategory::Few
    );
}

#[test]
fn bundle_dispatches_cldr_plurals_across_six_language_families() {
    let en = MessageCatalog::new("en").with_plural_forms(
        "files",
        PluralForms::new("{count} files in {dir}").with_one("1 file in {dir}"),
    );
    let zh = MessageCatalog::new("zh").with_plural_forms(
        "files",
        PluralForms::new("{dir} 中有 {count} 个文件").with_one("unused one"),
    );
    let fr = MessageCatalog::new("fr").with_plural_forms(
        "files",
        PluralForms::new("{count} fichiers")
            .with_one("{count} fichier")
            .with_many("{count} de fichiers"),
    );
    let ru = MessageCatalog::new("ru").with_plural_forms(
        "files",
        PluralForms::new("{count} файла")
            .with_one("{count} файл")
            .with_few("{count} файла")
            .with_many("{count} файлов"),
    );
    let pl = MessageCatalog::new("pl").with_plural_forms(
        "files",
        PluralForms::new("{count} pliku")
            .with_one("{count} plik")
            .with_few("{count} pliki")
            .with_many("{count} plików"),
    );
    let ar = MessageCatalog::new("ar").with_plural_forms(
        "files",
        PluralForms::new("{count} ملف")
            .with_zero("لا ملفات")
            .with_one("ملف واحد")
            .with_two("ملفان")
            .with_few("{count} ملفات")
            .with_many("{count} ملفًا"),
    );

    let bundle = I18nBundle::new()
        .with_catalog(en)
        .with_catalog(zh)
        .with_catalog(fr)
        .with_catalog(ru)
        .with_catalog(pl)
        .with_catalog(ar);

    let loc_en = LocaleId::new("en-US");
    assert_eq!(
        bundle.t_plural_args(&loc_en, "files", 0, &[("dir", "src")]),
        "0 files in src"
    );
    assert_eq!(
        bundle.t_plural_args(&loc_en, "files", 1, &[("dir", "src")]),
        "1 file in src"
    );

    let loc_zh = LocaleId::new("zh-CN");
    assert_eq!(
        bundle.t_plural_args(&loc_zh, "files", 1, &[("dir", "src")]),
        "src 中有 1 个文件"
    );

    let loc_fr = LocaleId::new("fr-FR");
    assert_eq!(bundle.t_plural(&loc_fr, "files", 0), "0 fichier");
    assert_eq!(bundle.t_plural(&loc_fr, "files", 1), "1 fichier");
    assert_eq!(bundle.t_plural(&loc_fr, "files", 2), "2 fichiers");
    assert_eq!(
        bundle.t_plural(&loc_fr, "files", 1_000_000),
        "1000000 de fichiers"
    );

    let loc_ru = LocaleId::new("ru-RU");
    assert_eq!(bundle.t_plural(&loc_ru, "files", 0), "0 файлов");
    assert_eq!(bundle.t_plural(&loc_ru, "files", 1), "1 файл");
    assert_eq!(bundle.t_plural(&loc_ru, "files", 3), "3 файла");
    assert_eq!(bundle.t_plural(&loc_ru, "files", 11), "11 файлов");
    assert_eq!(bundle.t_plural(&loc_ru, "files", 21), "21 файл");
    assert_eq!(bundle.t_plural(&loc_ru, "files", 102), "102 файла");

    let loc_pl = LocaleId::new("pl-PL");
    assert_eq!(bundle.t_plural(&loc_pl, "files", 0), "0 plików");
    assert_eq!(bundle.t_plural(&loc_pl, "files", 1), "1 plik");
    assert_eq!(bundle.t_plural(&loc_pl, "files", 4), "4 pliki");
    assert_eq!(bundle.t_plural(&loc_pl, "files", 21), "21 plików");
    assert_eq!(bundle.t_plural(&loc_pl, "files", 22), "22 pliki");
    assert_eq!(bundle.t_plural(&loc_pl, "files", 100), "100 plików");

    let loc_ar = LocaleId::new("ar-SA");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 0), "لا ملفات");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 1), "ملف واحد");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 2), "ملفان");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 5), "5 ملفات");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 14), "14 ملفًا");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 100), "100 ملف");
    assert_eq!(bundle.t_plural(&loc_ar, "files", 102), "102 ملف");
}

#[test]
fn missing_plural_categories_fallback_to_other_and_interpolation_is_single_pass() {
    let partial = MessageTemplate::plural_forms(PluralForms::new("other:{count}").with_one("one"));
    for category in [
        PluralCategory::Zero,
        PluralCategory::Two,
        PluralCategory::Few,
        PluralCategory::Many,
        PluralCategory::Other,
    ] {
        assert_eq!(partial.resolve(category), "other:{count}");
    }
    assert_eq!(partial.resolve(PluralCategory::One), "one");

    let ar = MessageCatalog::new("ar").with_plural_forms(
        "partial",
        PluralForms::new("{count} items for {owner} {unclosed").with_two("two for {owner}"),
    );
    let bundle = I18nBundle::new().with_catalog(ar);
    let loc_ar = LocaleId::new("ar");

    // Missing `few` falls back to `other`; single-pass interpolation must not re-scan substituted `{count}`.
    assert_eq!(
        bundle.t_plural_args(&loc_ar, "partial", 5, &[("owner", "{count}")]),
        "5 items for {count} {unclosed"
    );
    assert_eq!(
        bundle.t_plural_args(&loc_ar, "partial", 2, &[("owner", "Ada")]),
        "two for Ada"
    );
}

#[test]
fn legacy_three_field_plural_json_deserializes_backward_compatibly() {
    let legacy_json = r#"{"Plural":{"zero":"No files","one":"1 file","other":"{count} files"}}"#;
    let decoded: MessageTemplate = serde_json::from_str(legacy_json).expect("decode legacy plural");
    assert_eq!(
        decoded,
        MessageTemplate::plural(Some("No files"), Some("1 file"), "{count} files")
    );

    let full = MessageTemplate::plural_forms(
        PluralForms::new("{count} other")
            .with_zero("zero")
            .with_one("one")
            .with_two("two")
            .with_few("{count} few")
            .with_many("{count} many"),
    );
    let encoded = serde_json::to_string(&full).expect("encode 6-category plural");
    let roundtrip: MessageTemplate =
        serde_json::from_str(&encoded).expect("decode 6-category plural");
    assert_eq!(roundtrip, full);
}

#[test]
fn fallback_catalog_uses_resolved_locale_plural_rules_and_unknown_language_defaults() {
    let en = MessageCatalog::new("en").with_plural_forms(
        "only_en",
        PluralForms::new("{count} files").with_one("1 file"),
    );
    let zh = MessageCatalog::new("zh").with_message("hello", "你好");
    let bundle = I18nBundle::new().with_catalog(en).with_catalog(zh);

    // `zh-CN` falls back to `en` catalog, so English plural rules apply to the English template.
    let zh_cn = LocaleId::new("zh-CN");
    assert_eq!(bundle.t_plural(&zh_cn, "only_en", 0), "0 files");
    assert_eq!(bundle.t_plural(&zh_cn, "only_en", 1), "1 file");
    assert_eq!(bundle.t_plural(&zh_cn, "only_en", 2), "2 files");

    let unknown = LocaleId::new("xx-ZZ");
    assert_eq!(
        PluralCategory::for_locale(&unknown, 0),
        PluralCategory::Other
    );
    assert_eq!(PluralCategory::for_locale(&unknown, 1), PluralCategory::One);
    assert_eq!(
        PluralCategory::for_locale(&unknown, 2),
        PluralCategory::Other
    );
}
