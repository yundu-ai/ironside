use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::package::workspace_root;

use super::{
    ARKTS_DTS_OUT_REL, ARKTS_OUT_REL, BindgenArgs, BindgenCommand, JNI_C_OUT_REL, KOTLIN_OUT_REL,
    NAPI_C_OUT_REL, SCHEMA_REL_PATH, SWIFT_OUT_REL, execute_bindgen, parse_bindgen_args,
    parser::parse_abi_schema, render_all_bindings,
};

static BINDGEN_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

#[test]
fn parse_bindgen_args_handles_help_check_and_unknown_flags() {
    assert_eq!(
        parse_bindgen_args(&[]),
        Ok(BindgenCommand::Run(BindgenArgs { check: false }))
    );
    assert_eq!(
        parse_bindgen_args(&["--check".into()]),
        Ok(BindgenCommand::Run(BindgenArgs { check: true }))
    );
    assert_eq!(
        parse_bindgen_args(&["--help".into()]),
        Ok(BindgenCommand::Help)
    );
    assert!(parse_bindgen_args(&["--bogus".into()]).is_err());
}

#[test]
fn parses_workspace_abi_schema_and_enforces_zero_modified_utf8_in_generated_jni() {
    let root = workspace_root().expect("workspace root");
    let src = fs::read_to_string(root.join(SCHEMA_REL_PATH)).expect("read abi_schema.rs");
    let doc = parse_abi_schema(&src).expect("parse abi_schema.rs");

    assert_eq!(doc.layer_a_symbols.len(), 26);
    assert_eq!(doc.enums.len(), 8);
    assert_eq!(doc.structs.len(), 11);
    assert_eq!(doc.methods.len(), 32);
    assert_eq!(doc.layer_a_symbols.len() + doc.methods.len(), 58);

    let outputs = render_all_bindings(&root).expect("render all bindings");
    assert_eq!(outputs.len(), 6);

    let (_, jni_c) = outputs
        .iter()
        .find(|(rel, _)| rel == JNI_C_OUT_REL)
        .expect("generated jni c");
    assert!(
        !jni_c.contains("NewStringUTF(") && !jni_c.contains("GetStringUTFChars("),
        "generated JNI C code must never call Modified UTF-8 NewStringUTF/GetStringUTFChars"
    );
    assert!(jni_c.contains("ironside_jni_utf8_to_jstring("));
    assert!(jni_c.contains("ironside_jni_jstring_to_utf8("));
    assert!(jni_c.contains("ironside_string_free("));
}

#[test]
fn bindgen_check_detects_missing_or_drifted_outputs_and_passes_when_fresh() {
    let root = workspace_root().expect("workspace root");
    let seq = BINDGEN_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!(
        "ironside-xtask-bindgen-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let schema_dst = tmp.join(SCHEMA_REL_PATH);
    fs::create_dir_all(schema_dst.parent().unwrap()).unwrap();
    fs::copy(root.join(SCHEMA_REL_PATH), &schema_dst).unwrap();

    // Missing outputs fail --check.
    assert!(execute_bindgen(&tmp, &BindgenArgs { check: true }).is_err());

    // Generating populates all 6 outputs; subsequent --check passes.
    let generated = execute_bindgen(&tmp, &BindgenArgs { check: false }).expect("generate");
    assert_eq!(generated.len(), 6);
    execute_bindgen(&tmp, &BindgenArgs { check: true }).expect("fresh check passes");

    // Mutating any generated file causes --check to fail and pinpoints the exact drifted path & line.
    let all_outputs = [
        SWIFT_OUT_REL,
        KOTLIN_OUT_REL,
        JNI_C_OUT_REL,
        ARKTS_OUT_REL,
        ARKTS_DTS_OUT_REL,
        NAPI_C_OUT_REL,
    ];
    for target_rel in all_outputs {
        let target_path = tmp.join(target_rel);
        let original = fs::read_to_string(&target_path).unwrap();
        let line_count = original.lines().count();
        let mutated = format!("{original}/* manual drift */\n");
        fs::write(&target_path, mutated).unwrap();

        let err = execute_bindgen(&tmp, &BindgenArgs { check: true }).unwrap_err();
        assert!(
            err.contains(target_rel),
            "expected drift error to pinpoint {target_rel}, got: {err}"
        );
        assert!(
            err.contains(&format!("line {}", line_count + 1)),
            "expected drift error to report first differing line {}, got: {err}",
            line_count + 1
        );
        for other_rel in all_outputs {
            if other_rel != target_rel {
                assert!(
                    !err.contains(other_rel),
                    "untouched file {other_rel} must not be reported when only {target_rel} drifted: {err}"
                );
            }
        }

        fs::write(&target_path, original).unwrap();
        execute_bindgen(&tmp, &BindgenArgs { check: true }).expect("restored check passes");
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn napi_generator_emits_pre_export_dirty_sync_and_workspace_outputs_match_schema() {
    let root = workspace_root().expect("workspace root");
    let outputs = render_all_bindings(&root).expect("render all bindings");
    let (_, napi_c) = outputs
        .iter()
        .find(|(rel, _)| rel == NAPI_C_OUT_REL)
        .expect("generated napi c");

    let fn_start = napi_c
        .find("static napi_value napi_cp_export_native_controls_json(")
        .expect("export_native_controls_json wrapper");
    let fn_body = &napi_c[fn_start..];
    let fn_end = fn_body.find("\n}\n").expect("wrapper closing brace");
    let wrapper = &fn_body[..fn_end];
    let sync_pos = wrapper
        .find("(void)ironside_app_sync_if_dirty(app);")
        .expect("generated N-API wrapper must sync dirty state before exporting native controls");
    let export_pos = wrapper
        .find("ironside_app_export_native_controls_json(app)")
        .expect("generated N-API wrapper must export native controls");
    assert!(
        sync_pos < export_pos,
        "ironside_app_sync_if_dirty(app) must run before ironside_app_export_native_controls_json(app)"
    );

    execute_bindgen(&root, &BindgenArgs { check: true })
        .expect("workspace generated bindings must match abi_schema.rs with zero manual drift");
}
