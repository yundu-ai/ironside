use std::ffi::c_void;
use std::ptr;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_ui::app_controller::{AppController, HapticFeedbackKind, ScreenOrientation};

use super::ScrollAndInputPage;

#[test]
fn orientation_transitions_and_callback_only_fire_on_portrait_landscape_crossings() {
    let editor = Signal::new(TextEditor::new());
    let mut ctrl = AppController::new();
    ctrl.start(ScrollAndInputPage { editor });
    ctrl.attach_headless_surface(640, 800, 2.0)
        .expect("attach portrait headless surface");
    assert_eq!(ctrl.orientation(), ScreenOrientation::Portrait);

    let events: Arc<Mutex<Vec<ScreenOrientation>>> = Arc::new(Mutex::new(Vec::new()));
    let events_cb = Arc::clone(&events);
    ctrl.set_orientation_callback(move |orientation| {
        events_cb.lock().unwrap().push(orientation);
    });

    // Portrait -> Portrait does not fire callback.
    ctrl.resize(600, 800, 2.0);
    assert_eq!(ctrl.orientation(), ScreenOrientation::Portrait);
    assert!(events.lock().unwrap().is_empty());

    // Portrait -> Landscape crosses boundary and fires callback.
    ctrl.resize(900, 600, 2.0);
    assert_eq!(ctrl.orientation(), ScreenOrientation::Landscape);
    assert_eq!(*events.lock().unwrap(), vec![ScreenOrientation::Landscape]);

    // Landscape -> Landscape does not fire again.
    ctrl.resize(1000, 600, 2.0);
    assert_eq!(ctrl.orientation(), ScreenOrientation::Landscape);
    assert_eq!(*events.lock().unwrap(), vec![ScreenOrientation::Landscape]);

    // Square (width == height) resolves to Portrait (width > height => Landscape, else Portrait).
    ctrl.resize(600, 600, 2.0);
    assert_eq!(ctrl.orientation(), ScreenOrientation::Portrait);
    assert_eq!(
        *events.lock().unwrap(),
        vec![ScreenOrientation::Landscape, ScreenOrientation::Portrait]
    );

    // Portrait -> Landscape fires again.
    ctrl.resize(800, 500, 2.0);
    assert_eq!(ctrl.orientation(), ScreenOrientation::Landscape);
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            ScreenOrientation::Landscape,
            ScreenOrientation::Portrait,
            ScreenOrientation::Landscape,
        ]
    );

    #[allow(unsafe_code)]
    unsafe {
        use ironside_ui::mobile_bridge::{
            ironside_app_attach_headless, ironside_app_create_todo_kernel, ironside_app_destroy,
            ironside_app_orientation, ironside_app_resize,
        };
        assert_eq!(ironside_app_orientation(ptr::null()), -1);
        let handle = ironside_app_create_todo_kernel();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_attach_headless(handle, 390, 844, 3.0), 0);
        assert_eq!(ironside_app_orientation(handle), 0);
        assert_eq!(ironside_app_resize(handle, 844, 390, 3.0), 0);
        assert_eq!(ironside_app_orientation(handle), 1);
        ironside_app_destroy(handle);
    }
}

struct HapticFfiState {
    codes: Mutex<Vec<i32>>,
    releases: AtomicUsize,
}

#[allow(unsafe_code)]
extern "C" fn record_haptic_ffi(kind_code: i32, user_data: *mut c_void) {
    let state = unsafe { &*(user_data as *const HapticFfiState) };
    state.codes.lock().unwrap().push(kind_code);
}

#[allow(unsafe_code)]
extern "C" fn release_haptic_ffi(user_data: *mut c_void) {
    let state = unsafe { Arc::from_raw(user_data as *const HapticFfiState) };
    state.releases.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn haptic_callback_and_ffi_exact_once_release() {
    assert_eq!(
        HapticFeedbackKind::from_code(0),
        Some(HapticFeedbackKind::Light)
    );
    assert_eq!(
        HapticFeedbackKind::from_code(1),
        Some(HapticFeedbackKind::Medium)
    );
    assert_eq!(
        HapticFeedbackKind::from_code(2),
        Some(HapticFeedbackKind::Heavy)
    );
    assert_eq!(
        HapticFeedbackKind::from_code(3),
        Some(HapticFeedbackKind::Selection)
    );
    assert_eq!(
        HapticFeedbackKind::from_code(4),
        Some(HapticFeedbackKind::Success)
    );
    assert_eq!(
        HapticFeedbackKind::from_code(5),
        Some(HapticFeedbackKind::Warning)
    );
    assert_eq!(
        HapticFeedbackKind::from_code(6),
        Some(HapticFeedbackKind::Error)
    );
    assert_eq!(HapticFeedbackKind::from_code(-1), None);
    assert_eq!(HapticFeedbackKind::from_code(7), None);

    let mut ctrl = AppController::new();
    assert!(!ctrl.trigger_haptic(HapticFeedbackKind::Light));

    let captured: Arc<Mutex<Vec<HapticFeedbackKind>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_cb = Arc::clone(&captured);
    ctrl.set_haptic_callback(move |kind| {
        captured_cb.lock().unwrap().push(kind);
    });
    assert!(ctrl.trigger_haptic(HapticFeedbackKind::Selection));
    assert!(ctrl.trigger_haptic(HapticFeedbackKind::Success));
    assert_eq!(
        *captured.lock().unwrap(),
        vec![HapticFeedbackKind::Selection, HapticFeedbackKind::Success]
    );

    ctrl.clear_haptic_callback();
    assert!(!ctrl.trigger_haptic(HapticFeedbackKind::Error));

    #[allow(unsafe_code)]
    unsafe {
        use ironside_ui::mobile_bridge::{
            ironside_app_create_todo_kernel, ironside_app_destroy,
            ironside_app_set_haptic_callback, ironside_app_trigger_haptic,
        };
        assert_eq!(ironside_app_trigger_haptic(ptr::null_mut(), 0), -1);

        let untouched = Arc::new(HapticFfiState {
            codes: Mutex::new(Vec::new()),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_haptic_callback(
                ptr::null_mut(),
                Some(record_haptic_ffi),
                Arc::as_ptr(&untouched) as *mut c_void,
                Some(release_haptic_ffi),
            ),
            -1
        );
        // Failed registration on null handle MUST NOT invoke release_fn.
        assert_eq!(untouched.releases.load(Ordering::SeqCst), 0);

        let handle = ironside_app_create_todo_kernel();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_trigger_haptic(handle, 0), 0);
        assert_eq!(ironside_app_trigger_haptic(handle, -1), -1);
        assert_eq!(ironside_app_trigger_haptic(handle, 99), -1);

        let first = Arc::new(HapticFfiState {
            codes: Mutex::new(Vec::new()),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_haptic_callback(
                handle,
                Some(record_haptic_ffi),
                Arc::into_raw(Arc::clone(&first)) as *mut c_void,
                Some(release_haptic_ffi),
            ),
            0
        );
        assert_eq!(ironside_app_trigger_haptic(handle, 0), 1);
        assert_eq!(ironside_app_trigger_haptic(handle, 3), 1);
        assert_eq!(ironside_app_trigger_haptic(handle, 6), 1);
        assert_eq!(*first.codes.lock().unwrap(), vec![0, 3, 6]);
        assert_eq!(first.releases.load(Ordering::SeqCst), 0);

        // Replacing releases `first` exactly once.
        let second = Arc::new(HapticFfiState {
            codes: Mutex::new(Vec::new()),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_haptic_callback(
                handle,
                Some(record_haptic_ffi),
                Arc::into_raw(Arc::clone(&second)) as *mut c_void,
                Some(release_haptic_ffi),
            ),
            0
        );
        assert_eq!(first.releases.load(Ordering::SeqCst), 1);
        assert_eq!(second.releases.load(Ordering::SeqCst), 0);
        assert_eq!(ironside_app_trigger_haptic(handle, 4), 1);
        assert_eq!(*second.codes.lock().unwrap(), vec![4]);

        // Clearing releases `second` exactly once.
        assert_eq!(
            ironside_app_set_haptic_callback(handle, None, ptr::null_mut(), None),
            0
        );
        assert_eq!(second.releases.load(Ordering::SeqCst), 1);
        assert_eq!(ironside_app_trigger_haptic(handle, 1), 0);

        // Destroying handle releases `third` exactly once.
        let third = Arc::new(HapticFfiState {
            codes: Mutex::new(Vec::new()),
            releases: AtomicUsize::new(0),
        });
        assert_eq!(
            ironside_app_set_haptic_callback(
                handle,
                Some(record_haptic_ffi),
                Arc::into_raw(Arc::clone(&third)) as *mut c_void,
                Some(release_haptic_ffi),
            ),
            0
        );
        ironside_app_destroy(handle);
        assert_eq!(third.releases.load(Ordering::SeqCst), 1);
    }
}
