use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::slice;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ironside_core::os_capabilities::{
    CAP_BIOMETRICS_AUTHENTICATE, CAP_CLIPBOARD_READ, CAP_DEEPLINK_OPEN, CAP_DEVICE_OBSERVE,
    CAP_NOTIFICATION_SEND, CAP_PERMISSION_QUERY, CAP_PICKER_OPEN, CAP_SECURE_STORAGE_WRITE,
    CAP_SHARE,
};
use ironside_ui::AppController;
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_destroy, ironside_app_dispatch_os_capability_json,
    ironside_app_set_os_capability_handler, ironside_app_take_os_capability_result_json,
    ironside_string_free,
};
use serde_json::{Value, json};

pub(crate) type PlatformMeta = (&'static str, &'static str, &'static str);
pub(crate) const PLATFORMS: [PlatformMeta; 3] = [
    ("ios", "face", "com.apple.UIKit.activity.CopyToPasteboard"),
    ("android", "fingerprint", "android.intent.action.SEND"),
    ("harmonyos", "face", "ohos.want.action.sendData"),
];

pub(crate) struct HostBridge {
    meta: PlatformMeta,
    deny: bool,
    secrets: Mutex<HashMap<(String, String), String>>,
    clipboard: Mutex<Option<String>>,
    pub(crate) calls: AtomicUsize,
}

fn ok(data: Value) -> Value {
    json!({"ok": true, "data": data})
}

fn err(code: &str, msg: String) -> Value {
    json!({"ok": false, "code": code, "error": msg})
}

impl HostBridge {
    pub(crate) fn new(meta: PlatformMeta, deny: bool) -> Self {
        Self {
            meta,
            deny,
            secrets: Mutex::new(HashMap::new()),
            clipboard: Mutex::new(None),
            calls: AtomicUsize::new(0),
        }
    }

    fn execute(&self, req: &Value) -> Value {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let d = req["domain"].as_str().unwrap_or("");
        let op = req["op"].as_str().unwrap_or("");
        let pm = &req["params"];
        let (p, bio, target) = self.meta;
        if self.deny {
            return match (d, op) {
                ("permissions", "check") => ok(json!({"status": "denied"})),
                ("permissions", "request") => ok(json!({"status": "permanently_denied"})),
                ("biometrics", "authenticate") | ("share_picker", "share" | "pick_files") => {
                    err("cancelled", format!("{p} cancelled {d}"))
                }
                ("device_state", "sample") => err("restricted", format!("{p} restricted")),
                _ => err("denied", format!("{p} denied {d}.{op}")),
            };
        }
        let skey = || {
            (
                pm["service"].as_str().unwrap_or("").to_string(),
                pm["account"].as_str().unwrap_or("").to_string(),
            )
        };
        match (d, op) {
            ("secure_storage", "set") => {
                let b64 = pm["secret_base64"].as_str().unwrap_or("").to_string();
                self.secrets.lock().unwrap().insert(skey(), b64);
                ok(json!({}))
            }
            ("secure_storage", "get") => match self.secrets.lock().unwrap().get(&skey()).cloned() {
                Some(b64) => ok(json!({"found": true, "secret_base64": b64})),
                None => ok(json!({"found": false})),
            },
            ("permissions", "check" | "request") => ok(json!({"status": "granted"})),
            ("biometrics", "authenticate") => ok(json!({"authenticated": true, "used_kind": bio})),
            ("notifications", "post") => {
                let id = pm["id"].as_str().unwrap_or("n");
                ok(json!({"id": format!("{p}-{id}"), "delivered": true}))
            }
            ("share_picker", "share") => ok(json!({"completed": true, "target_activity": target})),
            ("share_picker", "pick_files") => {
                let f = format!("{p}.pdf");
                let path = format!("/tmp/{f}");
                ok(json!({"items": [{"path_or_uri": path, "display_name": f, "size_bytes": 2048}]}))
            }
            ("deep_links", "open_url") => ok(json!({"opened": true})),
            ("clipboard", "write_text") => {
                *self.clipboard.lock().unwrap() = pm["text"].as_str().map(str::to_string);
                ok(json!({}))
            }
            ("clipboard", "read_text") => match self.clipboard.lock().unwrap().clone() {
                Some(t) => ok(json!({"found": true, "text": t})),
                None => ok(json!({"found": false})),
            },
            ("device_state", "sample") => ok(j(
                r#"{"network":"wifi","network_metered":false,"battery_level_percent":88,"charging":true,"power_source":"ac","low_power_mode":false,"thermal_state":"nominal"}"#,
            )),
            _ => err("unsupported", format!("{p}:{d}.{op}")),
        }
    }
}

static HOST_STRING_FREES: AtomicUsize = AtomicUsize::new(0);

#[allow(unsafe_code)]
extern "C" fn native_os_handler(ptr: *const u8, len: usize, ud: *mut c_void) -> *mut c_char {
    if ud.is_null() || (len > 0 && ptr.is_null()) {
        return ptr::null_mut();
    }
    let bytes = if len == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(ptr, len) }
    };
    let Some(req) = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
    else {
        return ptr::null_mut();
    };
    let host = unsafe { &*(ud as *const HostBridge) };
    CString::new(host.execute(&req).to_string()).map_or(ptr::null_mut(), CString::into_raw)
}

#[allow(unsafe_code)]
extern "C" fn native_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        HOST_STRING_FREES.fetch_add(1, Ordering::SeqCst);
        unsafe { drop(CString::from_raw(ptr)) };
    }
}

#[allow(unsafe_code)]
pub(crate) fn set_host(h: *mut IronsideAppHandle, host: Option<&HostBridge>) -> i32 {
    let ud = host.map_or(ptr::null_mut(), |b| (b as *const HostBridge) as *mut c_void);
    let (cb, free) = if host.is_some() {
        (Some(native_os_handler as _), Some(native_string_free as _))
    } else {
        (None, None)
    };
    unsafe { ironside_app_set_os_capability_handler(h, cb, free, ud) }
}

#[allow(unsafe_code)]
pub(crate) fn destroy(h: *mut IronsideAppHandle) {
    unsafe { ironside_app_destroy(h) };
}

pub(crate) fn j(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap()
}

pub(crate) fn call(
    h: *mut IronsideAppHandle,
    actor: &str,
    action: &str,
    params: Value,
) -> (i32, Value) {
    let body = json!({"action": action, "actor": actor, "params": params}).to_string();
    #[allow(unsafe_code)]
    unsafe {
        let rc = ironside_app_dispatch_os_capability_json(h, body.as_ptr(), body.len());
        let raw = ironside_app_take_os_capability_result_json(h);
        assert!(!raw.is_null(), "expected structured JSON response");
        let parsed = j(CStr::from_ptr(raw).to_str().unwrap());
        ironside_string_free(raw);
        assert!(ironside_app_take_os_capability_result_json(h).is_null());
        (rc, parsed)
    }
}

pub(crate) fn human(h: *mut IronsideAppHandle, action: &str, params: Value) -> (i32, Value) {
    call(h, "human", action, params)
}

pub(crate) static HOST_FREE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn with_host(
    meta: PlatformMeta,
    deny: bool,
    min_calls: usize,
    body: impl FnOnce(*mut IronsideAppHandle, &HostBridge),
) {
    let _guard = HOST_FREE_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let host = Box::new(HostBridge::new(meta, deny));
    let frees_before = HOST_STRING_FREES.load(Ordering::SeqCst);
    let h = IronsideAppHandle::from_controller(AppController::new());
    assert_eq!(set_host(h, Some(&host)), 0);
    body(h, &host);
    let total = host.calls.load(Ordering::SeqCst);
    let freed = HOST_STRING_FREES.load(Ordering::SeqCst) - frees_before;
    assert!(
        total >= min_calls && freed == total,
        "calls={total} freed={freed}"
    );
    assert_eq!(set_host(h, None), 0);
    destroy(h);
}

pub(crate) fn deny_probes() -> [(&'static str, &'static str, &'static str); 8] {
    let sec = r#"{"service":"s","account":"a","secret_utf8":"v"}"#;
    let ntf = r#"{"request":{"id":"n","title":"T","body":"B"}}"#;
    let url = r#"{"url":"javascript:alert(1)"}"#;
    [
        ("[denied]", CAP_SECURE_STORAGE_WRITE, sec),
        (
            "[cancelled]",
            CAP_BIOMETRICS_AUTHENTICATE,
            r#"{"reason":"Unlock"}"#,
        ),
        ("[denied]", CAP_NOTIFICATION_SEND, ntf),
        ("[cancelled]", CAP_SHARE, r#"{"text":"Shared"}"#),
        ("[cancelled]", CAP_PICKER_OPEN, r#"{"op":"pick_files"}"#),
        ("[denied]", CAP_DEEPLINK_OPEN, url),
        ("[denied]", CAP_CLIPBOARD_READ, r#"{"format":"text"}"#),
        ("[restricted]", CAP_DEVICE_OBSERVE, r#"{}"#),
    ]
}

pub(crate) fn assert_all_eight_unsupported(h: *mut IronsideAppHandle, phase: &str) {
    let perm = (
        "unsupported",
        CAP_PERMISSION_QUERY,
        r#"{"permission":"camera"}"#,
    );
    for (_, action, raw) in std::iter::once(perm).chain(deny_probes()) {
        let (rc, res) = human(h, action, j(raw));
        let msg = res["error"].as_str().unwrap_or("").to_ascii_lowercase();
        assert_eq!(
            (rc, res["ok"].as_bool()),
            (-2, Some(false)),
            "{phase} {action}: {res}"
        );
        assert!(msg.contains("unsupported"), "{phase} {action}: {res}");
    }
}
