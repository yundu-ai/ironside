//! Platform-specific OS global hotkey registration backends (Windows, Linux X11, macOS, wasm32).

#[cfg(target_os = "windows")]
mod imp {
    use std::ptr;

    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};

    use super::super::GlobalHotkeySpec;
    use super::super::keymap::{map_windows_modifiers, map_windows_virtual_key};

    #[derive(Default)]
    pub(crate) struct NativeHotkeyBackend;

    impl NativeHotkeyBackend {
        #[allow(unsafe_code)]
        pub(crate) fn register(&mut self, spec: &GlobalHotkeySpec) -> Result<(), String> {
            let win_id = i32::try_from(spec.id)
                .map_err(|_| format!("Windows hotkey id {} exceeds i32::MAX", spec.id))?;
            let vk = map_windows_virtual_key(&spec.key)?;
            let mods = map_windows_modifiers(spec.modifiers);
            // SAFETY: Passing null `HWND` binds the hotkey to the calling thread's message queue;
            // `RegisterHotKey` validates arguments and returns 0 on failure.
            let ok = unsafe { RegisterHotKey(ptr::null_mut(), win_id, mods, vk) };
            if ok == 0 {
                return Err(format!(
                    "Win32 RegisterHotKey failed for id {} (`{}`)",
                    spec.id, spec.key
                ));
            }
            Ok(())
        }

        #[allow(unsafe_code)]
        pub(crate) fn unregister(&mut self, id: u32) -> Result<(), String> {
            let win_id = i32::try_from(id)
                .map_err(|_| format!("Windows hotkey id {id} exceeds i32::MAX"))?;
            // SAFETY: Matches the thread-scoped registration created with null `HWND`.
            let ok = unsafe { UnregisterHotKey(ptr::null_mut(), win_id) };
            if ok == 0 {
                return Err(format!("Win32 UnregisterHotKey failed for id {id}"));
            }
            Ok(())
        }

        #[allow(unsafe_code)]
        pub(crate) fn poll_events(&mut self) -> Vec<u32> {
            let mut out = Vec::new();
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            // SAFETY: Non-blocking poll filtered strictly to `WM_HOTKEY` on the calling thread queue.
            while unsafe {
                PeekMessageW(&mut msg, ptr::null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE)
            } != 0
            {
                if let Ok(id) = u32::try_from(msg.wParam) {
                    out.push(id);
                }
            }
            out
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::collections::HashMap;

    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask, Window};
    use x11rb::rust_connection::RustConnection;

    use super::super::GlobalHotkeySpec;
    use super::super::keymap::{map_x11_keysym, map_x11_modifiers};

    #[derive(Default)]
    pub(crate) struct NativeHotkeyBackend {
        session: Option<(RustConnection, Window)>,
        grabbed: HashMap<u32, (u8, ModMask)>,
    }

    impl NativeHotkeyBackend {
        fn ensure_session(&mut self) -> Result<&(RustConnection, Window), String> {
            if self.session.is_none() {
                if std::env::var_os("DISPLAY").is_none() {
                    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                        return Err(
                            "global hotkeys via X11 grab_key are unsupported on pure Wayland sessions"
                                .to_string(),
                        );
                    }
                    return Err("no active X11 DISPLAY available for global hotkeys".to_string());
                }
                let (conn, screen_num) = RustConnection::connect(None)
                    .map_err(|err| format!("failed to connect to X11 display: {err}"))?;
                let root = conn
                    .setup()
                    .roots
                    .get(screen_num)
                    .ok_or_else(|| format!("X11 screen index {screen_num} out of bounds"))?
                    .root;
                self.session = Some((conn, root));
            }
            self.session
                .as_ref()
                .ok_or_else(|| "X11 session unavailable".to_string())
        }

        fn resolve_keycode(conn: &RustConnection, target_keysym: u32) -> Result<u8, String> {
            let min = conn.setup().min_keycode;
            let max = conn.setup().max_keycode;
            let count = max.saturating_sub(min).saturating_add(1);
            let mapping = conn
                .get_keyboard_mapping(min, count)
                .map_err(|err| format!("X11 get_keyboard_mapping failed: {err}"))?
                .reply()
                .map_err(|err| format!("X11 get_keyboard_mapping reply failed: {err}"))?;
            let per = usize::from(mapping.keysyms_per_keycode);
            if per == 0 {
                return Err("X11 keyboard mapping returned zero keysyms per keycode".to_string());
            }
            for (idx, chunk) in mapping.keysyms.chunks(per).enumerate() {
                if chunk.contains(&target_keysym) {
                    return Ok(min.saturating_add(idx as u8));
                }
            }
            Err(format!(
                "no X11 keycode found for keysym 0x{target_keysym:04x}"
            ))
        }

        pub(crate) fn register(&mut self, spec: &GlobalHotkeySpec) -> Result<(), String> {
            let keysym = map_x11_keysym(&spec.key)?;
            let mod_mask = ModMask::from(map_x11_modifiers(spec.modifiers));
            let (conn, root) = self.ensure_session()?;
            let keycode = Self::resolve_keycode(conn, keysym)?;
            conn.grab_key(
                false,
                *root,
                mod_mask,
                keycode,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .map_err(|err| format!("X11 grab_key send failed: {err}"))?
            .check()
            .map_err(|err| format!("X11 grab_key rejected: {err}"))?;
            let _ = conn.flush();
            self.grabbed.insert(spec.id, (keycode, mod_mask));
            Ok(())
        }

        pub(crate) fn unregister(&mut self, id: u32) -> Result<(), String> {
            let Some((keycode, mod_mask)) = self.grabbed.remove(&id) else {
                return Ok(());
            };
            if let Some((conn, root)) = &self.session {
                conn.ungrab_key(keycode, *root, mod_mask)
                    .map_err(|err| format!("X11 ungrab_key failed: {err}"))?;
                let _ = conn.flush();
            }
            Ok(())
        }

        pub(crate) fn poll_events(&mut self) -> Vec<u32> {
            let Some((conn, _)) = &self.session else {
                return Vec::new();
            };
            let mut out = Vec::new();
            while let Ok(Some(ev)) = conn.poll_for_event() {
                if let x11rb::protocol::Event::KeyPress(kp) = ev {
                    for (&id, &(kc, mask)) in &self.grabbed {
                        let mask_bits: u16 = mask.into();
                        let state_bits: u16 = kp.state.into();
                        if kp.detail == kc && (state_bits & mask_bits) == mask_bits {
                            out.push(id);
                        }
                    }
                }
            }
            out
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Mutex, OnceLock};

    use super::super::GlobalHotkeySpec;
    use super::super::keymap::{map_macos_keycode, map_macos_modifiers};

    const HOTKEY_SIGNATURE: u32 = u32::from_be_bytes(*b"IRON");
    const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
    const K_EVENT_PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
    const TYPE_EVENT_HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventHotKeyId {
        signature: u32,
        id: u32,
    }

    #[repr(C)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    type EventHandlerUPP = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    fn macos_hotkey_queue() -> &'static Mutex<Vec<u32>> {
        static QUEUE: OnceLock<Mutex<Vec<u32>>> = OnceLock::new();
        QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    #[allow(unsafe_code)]
    unsafe extern "C" fn hotkey_event_callback(
        _next_handler: *mut c_void,
        event: *mut c_void,
        _user_data: *mut c_void,
    ) -> i32 {
        let mut hk_id = EventHotKeyId {
            signature: 0,
            id: 0,
        };
        let status = unsafe {
            GetEventParameter(
                event,
                K_EVENT_PARAM_DIRECT_OBJECT,
                TYPE_EVENT_HOT_KEY_ID,
                ptr::null_mut(),
                std::mem::size_of::<EventHotKeyId>(),
                ptr::null_mut(),
                (&mut hk_id as *mut EventHotKeyId).cast::<c_void>(),
            )
        };
        if status == 0 && hk_id.signature == HOTKEY_SIGNATURE {
            if let Ok(mut q) = macos_hotkey_queue().lock() {
                q.push(hk_id.id);
            }
        }
        0
    }

    #[allow(unsafe_code)]
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            in_target: *mut c_void,
            in_handler: EventHandlerUPP,
            in_num_types: u32,
            in_list: *const EventTypeSpec,
            in_user_data: *mut c_void,
            out_ref: *mut *mut c_void,
        ) -> i32;
        fn RemoveEventHandler(in_handler_ref: *mut c_void) -> i32;
        fn GetEventParameter(
            in_event: *mut c_void,
            in_name: u32,
            in_desired_type: u32,
            out_actual_type: *mut u32,
            in_buffer_size: usize,
            out_actual_size: *mut usize,
            out_data: *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(
            in_hot_key_code: u32,
            in_hot_key_modifiers: u32,
            in_hot_key_id: EventHotKeyId,
            in_target: *mut c_void,
            in_options: u32,
            out_ref: *mut *mut c_void,
        ) -> i32;
        fn UnregisterEventHotKey(in_hot_key: *mut c_void) -> i32;
    }

    #[derive(Default)]
    pub(crate) struct NativeHotkeyBackend {
        handles: HashMap<u32, *mut c_void>,
        handler_ref: Option<*mut c_void>,
    }

    impl Drop for NativeHotkeyBackend {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if let Some(href) = self.handler_ref.take() {
                unsafe {
                    let _ = RemoveEventHandler(href);
                }
            }
        }
    }

    impl NativeHotkeyBackend {
        #[allow(unsafe_code)]
        fn ensure_handler_installed(&mut self, target: *mut c_void) {
            if self.handler_ref.is_some() {
                return;
            }
            let spec = EventTypeSpec {
                event_class: K_EVENT_CLASS_KEYBOARD,
                event_kind: K_EVENT_HOT_KEY_PRESSED,
            };
            let mut out_ref: *mut c_void = ptr::null_mut();
            let status = unsafe {
                InstallEventHandler(
                    target,
                    hotkey_event_callback,
                    1,
                    &spec,
                    ptr::null_mut(),
                    &mut out_ref,
                )
            };
            if status == 0 && !out_ref.is_null() {
                self.handler_ref = Some(out_ref);
            }
        }

        #[allow(unsafe_code)]
        pub(crate) fn register(&mut self, spec: &GlobalHotkeySpec) -> Result<(), String> {
            let keycode = map_macos_keycode(&spec.key)?;
            let mods = map_macos_modifiers(spec.modifiers);
            let hk_id = EventHotKeyId {
                signature: HOTKEY_SIGNATURE,
                id: spec.id,
            };
            let mut handle: *mut c_void = ptr::null_mut();
            // SAFETY: `GetApplicationEventTarget` returns the Carbon application target;
            // `RegisterEventHotKey` writes an opaque `EventHotKeyRef` into `handle` on `noErr` (0).
            let target = unsafe { GetApplicationEventTarget() };
            if target.is_null() {
                return Err("Carbon GetApplicationEventTarget returned null".to_string());
            }
            self.ensure_handler_installed(target);
            let status =
                unsafe { RegisterEventHotKey(keycode, mods, hk_id, target, 0, &mut handle) };
            if status != 0 || handle.is_null() {
                return Err(format!(
                    "macOS RegisterEventHotKey failed with OSStatus {status} for id {}",
                    spec.id
                ));
            }
            self.handles.insert(spec.id, handle);
            Ok(())
        }

        #[allow(unsafe_code)]
        pub(crate) fn unregister(&mut self, id: u32) -> Result<(), String> {
            let Some(handle) = self.handles.remove(&id) else {
                return Ok(());
            };
            // SAFETY: `handle` came from a successful `RegisterEventHotKey` and was removed from
            // `self.handles`, ensuring it is unregistered at most once.
            let status = unsafe { UnregisterEventHotKey(handle) };
            if status != 0 {
                return Err(format!(
                    "macOS UnregisterEventHotKey failed with OSStatus {status} for id {id}"
                ));
            }
            Ok(())
        }

        pub(crate) fn poll_events(&mut self) -> Vec<u32> {
            macos_hotkey_queue()
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default()
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::super::GlobalHotkeySpec;

    #[derive(Default)]
    pub(crate) struct NativeHotkeyBackend;

    impl NativeHotkeyBackend {
        pub(crate) fn register(&mut self, _spec: &GlobalHotkeySpec) -> Result<(), String> {
            Err("global hotkeys unsupported on wasm".to_string())
        }

        pub(crate) fn unregister(&mut self, _id: u32) -> Result<(), String> {
            Ok(())
        }

        pub(crate) fn poll_events(&mut self) -> Vec<u32> {
            Vec::new()
        }
    }
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "linux",
    target_os = "macos",
    target_arch = "wasm32"
)))]
mod imp {
    use super::super::GlobalHotkeySpec;

    #[derive(Default)]
    pub(crate) struct NativeHotkeyBackend;

    impl NativeHotkeyBackend {
        pub(crate) fn register(&mut self, _spec: &GlobalHotkeySpec) -> Result<(), String> {
            Err("global hotkeys unsupported on this platform".to_string())
        }

        pub(crate) fn unregister(&mut self, _id: u32) -> Result<(), String> {
            Ok(())
        }

        pub(crate) fn poll_events(&mut self) -> Vec<u32> {
            Vec::new()
        }
    }
}

pub(super) use imp::NativeHotkeyBackend;
