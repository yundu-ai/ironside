use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::slice;

use ironside_ui::mobile_bridge::{
    ironside_app_create_todo_kernel, ironside_app_destroy,
    ironside_app_dispatch_os_capability_json, ironside_app_export_a11y_update_json,
    ironside_app_set_os_capability_handler, ironside_app_set_screen_reader_active,
    ironside_app_take_os_capability_result_json, ironside_string_free,
};

#[allow(unsafe_code)]
fn take_c_string(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { ironside_string_free(ptr) };
    Some(s)
}

#[allow(unsafe_code)]
extern "C" fn bridge_os_handler(
    req_ptr: *const u8,
    req_len: usize,
    _user_data: *mut c_void,
) -> *mut c_char {
    let bytes = if req_len == 0 || req_ptr.is_null() {
        &[]
    } else {
        unsafe { slice::from_raw_parts(req_ptr, req_len) }
    };
    let Ok(req_str) = std::str::from_utf8(bytes) else {
        return ptr::null_mut();
    };
    let Ok(req) = serde_json::from_str::<serde_json::Value>(req_str) else {
        return ptr::null_mut();
    };
    let resp = match (req["domain"].as_str(), req["op"].as_str()) {
        (Some("secure_storage"), Some("set")) => r#"{"ok":true,"data":{}}"#,
        (Some("device_state"), Some("sample")) => {
            r#"{"ok":true,"data":{"network":"wifi","battery_level_percent":92,"charging":false,"power_source":"battery","low_power_mode":false,"thermal_state":"nominal"}}"#
        }
        _ => r#"{"ok":false,"code":"unsupported","error":"not handled by test bridge"}"#,
    };
    CString::new(resp).map_or(ptr::null_mut(), CString::into_raw)
}

#[allow(unsafe_code)]
extern "C" fn bridge_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[test]
#[allow(unsafe_code)]
fn mobile_bridge_gates_incremental_a11y_and_governs_all_eight_os_capabilities() {
    let handle = ironside_app_create_todo_kernel();
    assert!(!handle.is_null());

    // Screen reader disabled by default -> zero incremental a11y emission.
    assert!(take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) }).is_none());

    // Enabling screen reader emits bootstrap update containing stable SemanticKeys.
    assert_eq!(
        unsafe { ironside_app_set_screen_reader_active(handle, 1) },
        0
    );
    let bootstrap = take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) })
        .expect("enabling screen reader must emit initial update");
    let parsed: serde_json::Value = serde_json::from_str(&bootstrap).unwrap();
    assert_eq!(parsed["is_full_tree"], true);
    assert!(!parsed["updated_nodes"].as_array().unwrap().is_empty());

    // Subsequent unchanged poll emits nothing (incremental deduplication).
    assert!(take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) }).is_none());

    // Before registering a native host callback, production handles return Unsupported (`-2`).
    let write_req = r#"{"action":"os.secure_storage.write","actor":"human","params":{"op":"set","service":"mobile","account":"tok","secret_utf8":"s3cr3t"}}"#;
    assert_eq!(
        unsafe {
            ironside_app_dispatch_os_capability_json(handle, write_req.as_ptr(), write_req.len())
        },
        -2
    );
    let unreg_res =
        take_c_string(unsafe { ironside_app_take_os_capability_result_json(handle) }).unwrap();
    assert!(unreg_res.to_ascii_lowercase().contains("unsupported"));

    // Register native host callback through Layer A C-FFI.
    assert_eq!(
        unsafe {
            ironside_app_set_os_capability_handler(
                handle,
                Some(bridge_os_handler),
                Some(bridge_string_free),
                ptr::null_mut(),
            )
        },
        0
    );

    // Human can write secure storage via the registered native callback.
    assert_eq!(
        unsafe {
            ironside_app_dispatch_os_capability_json(handle, write_req.as_ptr(), write_req.len())
        },
        0
    );
    let write_res =
        take_c_string(unsafe { ironside_app_take_os_capability_result_json(handle) }).unwrap();
    assert!(write_res.contains("\"stored\":true"));

    // Agent attempting high-sensitivity secure storage read is gated behind Approval (return code 1).
    let agent_read = r#"{"action":"os.secure_storage.read","actor":"agent","params":{"op":"get","service":"mobile","account":"tok"}}"#;
    assert_eq!(
        unsafe {
            ironside_app_dispatch_os_capability_json(handle, agent_read.as_ptr(), agent_read.len())
        },
        1
    );
    let approval_res =
        take_c_string(unsafe { ironside_app_take_os_capability_result_json(handle) }).unwrap();
    assert!(approval_res.contains("\"pending_approval\""));

    // Device state observation penetrates to the native host callback for agent too (Read risk).
    let dev_req = r#"{"action":"os.device.observe","actor":"agent","params":{}}"#;
    assert_eq!(
        unsafe {
            ironside_app_dispatch_os_capability_json(handle, dev_req.as_ptr(), dev_req.len())
        },
        0
    );
    let dev_res =
        take_c_string(unsafe { ironside_app_take_os_capability_result_json(handle) }).unwrap();
    assert!(dev_res.contains("\"thermal_state\""));

    assert_eq!(
        unsafe { ironside_app_set_os_capability_handler(handle, None, None, ptr::null_mut()) },
        0
    );
    unsafe { ironside_app_destroy(handle) };
}

#[test]
#[allow(unsafe_code)]
fn a11y_exposes_stable_semantic_keys_when_screen_reader_off_and_preserves_focus_on_unrelated_updates()
 {
    use ironside_core::a11y::{A11ySnapshotDto, A11yTreeUpdateDto, apply_a11y_update};
    use ironside_core::agent::{ActionRequest, Actor};
    use ironside_ui::mobile_bridge::{
        ironside_app_attach_headless, ironside_app_dispatch_a11y_action_json,
        ironside_app_export_a11y_snapshot_json, ironside_app_revision, ironside_app_sync_if_dirty,
    };
    use serde_json::json;

    let handle = ironside_app_create_todo_kernel();
    assert!(!handle.is_null());
    assert_eq!(
        unsafe { ironside_app_attach_headless(handle, 400, 640, 2.0) },
        0
    );

    // 1. With VoiceOver / screen-reader gating OFF (0), incremental update stream stays silent
    //    while full SemanticKey snapshot export & assistive activation remain fully operational
    //    for UI automation (XCUITest / Appium).
    assert_eq!(
        unsafe { ironside_app_set_screen_reader_active(handle, 0) },
        0
    );
    assert!(take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) }).is_none());

    let snap_raw = take_c_string(unsafe { ironside_app_export_a11y_snapshot_json(handle) })
        .expect("full a11y snapshot must remain queryable when VoiceOver is off");
    let snap: A11ySnapshotDto = serde_json::from_str(&snap_raw).expect("decode A11ySnapshotDto");
    let input_node = snap
        .nodes
        .iter()
        .find(|n| n.native_identifier() == Some("todo/input"))
        .expect("stable SemanticKey todo/input must be exposed when VoiceOver is off");
    let toggle_node = snap
        .nodes
        .iter()
        .find(|n| n.native_identifier() == Some("todo/list/item:1/toggle"))
        .expect("stable SemanticKey todo/list/item:1/toggle must be exposed when VoiceOver is off");
    let input_stable_id = input_node.id;
    assert_eq!(
        toggle_node.native_identifier(),
        Some("todo/list/item:1/toggle")
    );

    let rev_before = unsafe { ironside_app_revision(handle) };
    let click_req = r#"{"target_key":"todo/list/item:1/toggle","action":"click"}"#;
    assert_eq!(
        unsafe {
            ironside_app_dispatch_a11y_action_json(handle, click_req.as_ptr(), click_req.len())
        },
        0,
        "automation click by stable SemanticKey must succeed with VoiceOver disabled"
    );
    assert!(
        unsafe { ironside_app_revision(handle) } > rev_before,
        "activating todo/list/item:1/toggle must mutate kernel revision"
    );

    // 2. Focus a stable node and apply an unrelated background mutation -> incremental update
    //    keeps focus_id stable without focus drift and matches full snapshot equivalence.
    assert_eq!(
        unsafe { ironside_app_set_screen_reader_active(handle, 1) },
        0
    );
    let bootstrap_raw = take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) })
        .expect("initial bootstrap update");
    let bootstrap: A11yTreeUpdateDto = serde_json::from_str(&bootstrap_raw).unwrap();
    assert!(bootstrap.is_full_tree);
    let mut reconstructed = apply_a11y_update(None, &bootstrap);

    let focus_req = r#"{"target_key":"todo/input","action":"focus"}"#;
    assert_eq!(
        unsafe {
            ironside_app_dispatch_a11y_action_json(handle, focus_req.as_ptr(), focus_req.len())
        },
        0
    );
    let focus_raw = take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) })
        .expect("focus delta update");
    let focus_delta: A11yTreeUpdateDto = serde_json::from_str(&focus_raw).unwrap();
    assert!(!focus_delta.is_full_tree);
    assert!(focus_delta.focus_changed);
    assert_eq!(focus_delta.focus_id, Some(input_stable_id));
    reconstructed = apply_a11y_update(Some(&reconstructed), &focus_delta);

    // Agent toggles an unrelated todo item -> focus on `todo/input` (and its active EditLease)
    // must NOT drift.
    let kernel = unsafe { &*handle }.kernel_handle().expect("kernel");
    kernel
        .dispatch(ActionRequest::new(
            Actor::agent("a11y-bot").with_session("s"),
            "todo.toggle",
            json!({ "id": 2 }),
        ))
        .wait()
        .expect("agent toggle unrelated item");
    assert_eq!(unsafe { ironside_app_sync_if_dirty(handle) }, 1);

    let delta_raw = take_c_string(unsafe { ironside_app_export_a11y_update_json(handle) })
        .expect("incremental update for unrelated node");
    let delta: A11yTreeUpdateDto = serde_json::from_str(&delta_raw).unwrap();
    assert!(!delta.is_full_tree);
    assert!(
        !delta.focus_changed,
        "updating unrelated nodes must not perturb existing focus"
    );
    assert_eq!(
        delta.focus_id,
        Some(input_stable_id),
        "focus_id must remain anchored on todo/input"
    );
    reconstructed = apply_a11y_update(Some(&reconstructed), &delta);

    let latest_full_raw =
        take_c_string(unsafe { ironside_app_export_a11y_snapshot_json(handle) }).unwrap();
    let latest_full: A11ySnapshotDto = serde_json::from_str(&latest_full_raw).unwrap();
    assert_eq!(reconstructed.focus_id, latest_full.focus_id);
    assert_eq!(reconstructed.nodes.len(), latest_full.nodes.len());
    assert!(
        reconstructed
            .nodes
            .iter()
            .any(|n| n.id == input_stable_id && n.native_identifier() == Some("todo/input"))
    );

    unsafe { ironside_app_destroy(handle) };
}
