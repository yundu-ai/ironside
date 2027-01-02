use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{ActionRequest, Actor, DispatchOutcome};
use ironside_core::semantic::SemanticKey;
use serde_json::{Value, json};

use super::*;

struct CallbackCounters {
    wakes: AtomicUsize,
    releases: AtomicUsize,
}

#[allow(unsafe_code)]
extern "C" fn record_wake(user_data: *mut c_void) {
    let counters = unsafe { &*(user_data as *const CallbackCounters) };
    counters.wakes.fetch_add(1, Ordering::SeqCst);
}

#[allow(unsafe_code)]
extern "C" fn record_release(user_data: *mut c_void) {
    // Reconstruct the Arc transferred via `Arc::into_raw` and count its exact release.
    let counters = unsafe { Arc::from_raw(user_data as *const CallbackCounters) };
    counters.releases.fetch_add(1, Ordering::SeqCst);
}

#[test]
#[allow(unsafe_code)]
fn ffi_null_and_invalid_utf8_guards_return_error_codes_without_panicking() {
    unsafe {
        assert_eq!(ironside_app_state(ptr::null()), -1);
        assert_eq!(ironside_app_revision(ptr::null()), -1);
        assert_eq!(ironside_app_sync_if_dirty(ptr::null_mut()), -1);
        assert_eq!(ironside_app_sync_kernel(ptr::null_mut()), -1);
        assert_eq!(ironside_app_on_background(ptr::null_mut()), -1);
        assert_eq!(ironside_app_text_input(ptr::null_mut(), ptr::null(), 0), -1);
        assert_eq!(ironside_app_backspace(ptr::null_mut()), -1);
        assert_eq!(ironside_app_submit(ptr::null_mut()), -1);
        assert_eq!(ironside_app_pending_approval_count(ptr::null()), -1);
        assert!(ironside_app_pending_approvals_json(ptr::null()).is_null());
        let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        assert_eq!(
            ironside_app_ime_caret_rect(ptr::null(), &mut x, &mut y, &mut w, &mut h),
            -1
        );
        assert!(ironside_app_ime_text_context_json(ptr::null(), 16, 16).is_null());
        ironside_string_free(ptr::null_mut());
        assert_eq!(
            ironside_app_decide_approval(ptr::null_mut(), 1, 1, ptr::null(), 0),
            -1
        );

        let untouched = Arc::new(CallbackCounters {
            wakes: AtomicUsize::new(0),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_redraw_callback(
                ptr::null_mut(),
                Some(record_wake),
                Arc::as_ptr(&untouched) as *mut c_void,
                Some(record_release),
            ),
            -1
        );
        // Failed registration on null handle must not invoke release_fn.
        assert_eq!(untouched.releases.load(Ordering::SeqCst), 0);

        // Standalone handle rejects non-UTF-8 text & kernel-only approval decisions cleanly.
        let todo_handle = ironside_app_create_todo();
        assert_eq!(ironside_app_revision(todo_handle), -1);
        assert_eq!(ironside_app_pending_approval_count(todo_handle), 0);
        assert_eq!(
            ironside_app_decide_approval(todo_handle, 1, 1, ptr::null(), 0),
            -1
        );
        let invalid_utf8: [u8; 2] = [0xff, 0xfe];
        assert_eq!(
            ironside_app_on_key_utf8(todo_handle, invalid_utf8.as_ptr(), invalid_utf8.len()),
            -1
        );
        assert_eq!(
            ironside_app_text_input(todo_handle, invalid_utf8.as_ptr(), invalid_utf8.len()),
            -1
        );
        assert_eq!(ironside_app_text_input(todo_handle, ptr::null(), 3), -1);
        assert_eq!(
            ironside_app_decide_approval(
                todo_handle,
                1,
                1,
                invalid_utf8.as_ptr(),
                invalid_utf8.len()
            ),
            -1
        );
        ironside_app_destroy(todo_handle);
    }
}

#[test]
#[allow(unsafe_code)]
fn ffi_redraw_callback_releases_exactly_once_on_replace_clear_and_destroy() {
    unsafe {
        let handle = ironside_app_create_todo_kernel();
        assert!(!handle.is_null());
        let kernel = (&*handle).kernel_handle().expect("kernel mode");
        let agent = Actor::agent("ffi-bot").with_session("s1");

        let first = Arc::new(CallbackCounters {
            wakes: AtomicUsize::new(0),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_redraw_callback(
                handle,
                Some(record_wake),
                Arc::into_raw(Arc::clone(&first)) as *mut c_void,
                Some(record_release),
            ),
            0
        );

        kernel
            .dispatch(ActionRequest::new(
                agent.clone(),
                "todo.add",
                json!({ "title": "wake-1" }),
            ))
            .wait()
            .expect("agent add 1");
        assert_eq!(first.wakes.load(Ordering::SeqCst), 1);
        assert_eq!(first.releases.load(Ordering::SeqCst), 0);
        assert_eq!(ironside_app_sync_kernel(handle), 1);
        assert_eq!(ironside_app_revision(handle), 1);

        // Replacing callback drops the first subscription and releases `first` exactly once.
        let second = Arc::new(CallbackCounters {
            wakes: AtomicUsize::new(0),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_redraw_callback(
                handle,
                Some(record_wake),
                Arc::into_raw(Arc::clone(&second)) as *mut c_void,
                Some(record_release),
            ),
            0
        );
        assert_eq!(first.releases.load(Ordering::SeqCst), 1);
        assert_eq!(second.releases.load(Ordering::SeqCst), 0);

        kernel
            .dispatch(ActionRequest::new(
                agent.clone(),
                "todo.add",
                json!({ "title": "wake-2" }),
            ))
            .wait()
            .expect("agent add 2");
        assert_eq!(first.wakes.load(Ordering::SeqCst), 1);
        assert_eq!(second.wakes.load(Ordering::SeqCst), 1);

        // Clearing callback releases `second` exactly once and silences future updates.
        assert_eq!(
            ironside_app_set_redraw_callback(handle, None, ptr::null_mut(), None),
            0
        );
        assert_eq!(second.releases.load(Ordering::SeqCst), 1);

        kernel
            .dispatch(ActionRequest::new(
                agent.clone(),
                "todo.add",
                json!({ "title": "wake-3" }),
            ))
            .wait()
            .expect("agent add 3");
        assert_eq!(second.wakes.load(Ordering::SeqCst), 1);

        // Register a third callback and verify `ironside_app_destroy` releases it exactly once.
        let third = Arc::new(CallbackCounters {
            wakes: AtomicUsize::new(0),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_redraw_callback(
                handle,
                Some(record_wake),
                Arc::into_raw(Arc::clone(&third)) as *mut c_void,
                Some(record_release),
            ),
            0
        );
        ironside_app_destroy(handle);
        assert_eq!(third.releases.load(Ordering::SeqCst), 1);

        // Post-destroy mutations do not touch any released user_data.
        kernel
            .dispatch(ActionRequest::new(
                agent,
                "todo.add",
                json!({ "title": "post-destroy" }),
            ))
            .wait()
            .expect("post destroy add");
        assert_eq!(third.wakes.load(Ordering::SeqCst), 0);
        assert_eq!(third.releases.load(Ordering::SeqCst), 1);
    }
}

#[test]
#[allow(unsafe_code)]
fn ffi_approvals_json_and_decision_roundtrip_and_error_codes() {
    unsafe {
        let handle = ironside_app_create_todo_kernel();
        let kernel = (&*handle).kernel_handle().expect("kernel handle");
        let agent = Actor::agent("ffi-agent").with_session("s2");

        let outcome = kernel
            .dispatch(
                ActionRequest::new(agent, "todo.delete", json!({ "id": 1 }))
                    .with_target(SemanticKey::new("todo/list/item:1").unwrap()),
            )
            .wait()
            .expect("pending approval");
        let approval_id = match outcome {
            DispatchOutcome::PendingApproval(record) => record.id.value(),
            other => panic!("expected PendingApproval, got {other:?}"),
        };

        assert_eq!(ironside_app_sync_if_dirty(handle), 1);
        assert_eq!(ironside_app_pending_approval_count(handle), 1);

        let raw_json = ironside_app_pending_approvals_json(handle);
        assert!(!raw_json.is_null());
        let json_str = CStr::from_ptr(raw_json).to_str().expect("valid UTF-8");
        let parsed: Vec<Value> = serde_json::from_str(json_str).expect("valid JSON array");
        ironside_string_free(raw_json);

        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["id"].as_u64(), Some(approval_id));

        // Non-existent approval id returns -2.
        assert_eq!(
            ironside_app_decide_approval(handle, approval_id + 999, 1, ptr::null(), 0),
            -2
        );

        let reason = "mobile ffi approve";
        assert_eq!(
            ironside_app_decide_approval(handle, approval_id, 1, reason.as_ptr(), reason.len()),
            0
        );
        assert_eq!(ironside_app_pending_approval_count(handle), 0);
        assert_eq!(ironside_app_revision(handle), 1);

        // Deciding an already resolved approval returns -2.
        assert_eq!(
            ironside_app_decide_approval(handle, approval_id, 0, ptr::null(), 0),
            -2
        );

        // Verify soft-keyboard helpers & background teardown through FFI.
        (&mut *handle).controller_mut().focus_next();
        assert_eq!(kernel.snapshot().wait().active_leases.len(), 1);
        let text = "FFI输入Z";
        assert_eq!(
            ironside_app_text_input(handle, text.as_ptr(), text.len()),
            1
        );
        assert_eq!(ironside_app_backspace(handle), 1);
        assert_eq!(ironside_app_submit(handle), 1);
        assert_eq!(ironside_app_revision(handle), 2);
        assert_eq!(ironside_app_on_background(handle), 0);
        assert_eq!(ironside_app_state(handle), 3);
        assert!(kernel.snapshot().wait().active_leases.is_empty());

        ironside_app_destroy(handle);
    }
}

#[test]
#[allow(unsafe_code)]
fn ffi_rejects_non_finite_floats_and_invalid_surface_params() {
    unsafe {
        let handle = ironside_app_create_todo();
        assert!(!handle.is_null());

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ironside_app_on_touch(handle, 0, bad, 10.0), -1);
            assert_eq!(ironside_app_on_touch(handle, 0, 10.0, bad), -1);
            assert_eq!(ironside_app_on_touch_at(handle, 0, bad, 10.0, 1), -1);
            assert_eq!(ironside_app_on_touch_at(handle, 0, 10.0, bad, 1), -1);
            assert_eq!(ironside_app_on_multi_touch(handle, 1, 0, bad, 10.0, 1), -1);
            assert_eq!(ironside_app_on_multi_touch(handle, 1, 0, 10.0, bad, 1), -1);

            assert_eq!(
                ironside_app_set_safe_area_insets(handle, bad, 0.0, 0.0, 0.0),
                -1
            );
            assert_eq!(
                ironside_app_set_safe_area_insets(handle, 0.0, bad, 0.0, 0.0),
                -1
            );
            assert_eq!(
                ironside_app_set_safe_area_insets(handle, 0.0, 0.0, bad, 0.0),
                -1
            );
            assert_eq!(
                ironside_app_set_safe_area_insets(handle, 0.0, 0.0, 0.0, bad),
                -1
            );
            assert_eq!(ironside_app_set_soft_keyboard_height(handle, bad), -1.0);
        }

        let mut dummy_surface = 0u8;
        let surface_ptr = (&mut dummy_surface as *mut u8).cast::<c_void>();
        for bad_scale in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
            assert_eq!(
                ironside_app_attach_headless(handle, 400, 640, bad_scale),
                -1
            );
            assert_eq!(ironside_app_resize(handle, 400, 640, bad_scale), -1);
            assert_eq!(
                ironside_app_resume_headless(handle, 400, 640, bad_scale),
                -1
            );
            assert_eq!(
                ironside_app_attach_native_surface(handle, surface_ptr, 400, 640, bad_scale),
                -1
            );
        }

        for (w, h) in [(0, 640), (400, 0), (0, 0)] {
            assert_eq!(ironside_app_attach_headless(handle, w, h, 2.0), -1);
            assert_eq!(ironside_app_resize(handle, w, h, 2.0), -1);
            assert_eq!(ironside_app_resume_headless(handle, w, h, 2.0), -1);
            assert_eq!(
                ironside_app_attach_native_surface(handle, surface_ptr, w, h, 2.0),
                -1
            );
        }

        ironside_app_destroy(handle);
    }
}
