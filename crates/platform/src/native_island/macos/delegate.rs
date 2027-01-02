//! AppKit `NSTextFieldDelegate` / `NSControlTextEditingDelegate` event bridge for macOS native islands.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSControlTextEditingDelegate, NSText, NSTextDelegate, NSTextField, NSTextFieldDelegate,
    NSTextViewDelegate,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol};

use super::model::MacOsRawEvent;

/// Shared event queue and wake bridge written synchronously by AppKit delegate callbacks.
pub(super) struct MacOsSharedEvents {
    suppress_echo: Cell<bool>,
    queue: RefCell<Vec<MacOsRawEvent<usize>>>,
    wake_callback: RefCell<Option<Rc<dyn Fn()>>>,
}

impl MacOsSharedEvents {
    pub(super) fn new() -> Self {
        Self {
            suppress_echo: Cell::new(false),
            queue: RefCell::new(Vec::new()),
            wake_callback: RefCell::new(None),
        }
    }

    pub(super) fn set_echo_suppressed(&self, suppressed: bool) {
        self.suppress_echo.set(suppressed);
    }

    pub(super) fn is_echo_suppressed(&self) -> bool {
        self.suppress_echo.get()
    }

    pub(super) fn set_wake_callback(&self, callback: Rc<dyn Fn()>) {
        *self.wake_callback.borrow_mut() = Some(callback);
    }

    pub(super) fn drain(&self) -> Vec<MacOsRawEvent<usize>> {
        std::mem::take(&mut *self.queue.borrow_mut())
    }

    pub(super) fn trigger_wake(&self) {
        let cb = self.wake_callback.try_borrow().ok().and_then(|c| c.clone());
        if let Some(wake) = cb {
            wake();
        }
    }

    fn push_and_wake(&self, event: MacOsRawEvent<usize>) {
        if let Ok(mut queue) = self.queue.try_borrow_mut() {
            queue.push(event);
        }
        self.trigger_wake();
    }

    pub(super) fn on_begin_editing(&self, handle: usize) {
        self.push_and_wake(MacOsRawEvent::DidBeginEditing { handle });
    }

    pub(super) fn on_text_changed(&self, handle: usize, text: String) {
        if self.suppress_echo.get() {
            return;
        }
        self.push_and_wake(MacOsRawEvent::DidChangeText { handle, text });
    }

    pub(super) fn on_end_editing(&self, handle: usize, final_text: Option<String>) {
        self.push_and_wake(MacOsRawEvent::DidEndEditing { handle, final_text });
    }
}

pub(super) fn read_field_text(field: &NSTextField) -> String {
    if let Some(editor) = field.currentEditor() {
        editor.string().to_string()
    } else {
        field.stringValue().to_string()
    }
}

fn extract_notification_text(notification: &NSNotification) -> Option<String> {
    let obj = notification.object()?;
    match obj.downcast::<NSTextField>() {
        Ok(field) => Some(read_field_text(&field)),
        Err(obj) => obj
            .downcast::<NSText>()
            .ok()
            .map(|t| t.string().to_string()),
    }
}

pub(super) struct FieldDelegateIvars {
    handle: usize,
    events: Rc<MacOsSharedEvents>,
}

define_class!(
    // SAFETY:
    // - Superclass `NSObject` has no subclassing invariants.
    // - `MacOsFieldDelegate` is main-thread only (matching `NSTextFieldDelegate`) and
    //   implements no custom `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = FieldDelegateIvars]
    #[allow(unsafe_code)]
    pub(super) struct MacOsFieldDelegate;

    #[allow(unsafe_code)]
    unsafe impl NSObjectProtocol for MacOsFieldDelegate {}

    #[allow(unsafe_code)]
    unsafe impl NSControlTextEditingDelegate for MacOsFieldDelegate {
        #[unsafe(method(controlTextDidBeginEditing:))]
        fn control_text_did_begin_editing(&self, _notification: &NSNotification) {
            self.ivars().events.on_begin_editing(self.ivars().handle);
        }

        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, notification: &NSNotification) {
            if self.ivars().events.is_echo_suppressed() {
                return;
            }
            if let Some(text) = extract_notification_text(notification) {
                self.ivars()
                    .events
                    .on_text_changed(self.ivars().handle, text);
            }
        }

        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, notification: &NSNotification) {
            let final_text = if self.ivars().events.is_echo_suppressed() {
                None
            } else {
                extract_notification_text(notification)
            };
            self.ivars()
                .events
                .on_end_editing(self.ivars().handle, final_text);
        }
    }

    #[allow(unsafe_code)]
    unsafe impl NSTextFieldDelegate for MacOsFieldDelegate {}
);

impl MacOsFieldDelegate {
    #[allow(unsafe_code)]
    pub(super) fn new(
        mtm: MainThreadMarker,
        handle: usize,
        events: Rc<MacOsSharedEvents>,
    ) -> Retained<Self> {
        let this = mtm
            .alloc::<Self>()
            .set_ivars(FieldDelegateIvars { handle, events });
        // SAFETY: `NSObject::init` is the designated initializer of superclass `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

pub(super) type WakeSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub(super) struct ControlObserverIvars {
    wake: WakeSlot,
}

define_class!(
    // SAFETY:
    // - Superclass `NSObject` has no subclassing invariants.
    // - `MacOsControlObserver` is main-thread only (matching AppKit delegates/targets) and
    //   implements no custom `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ControlObserverIvars]
    #[allow(unsafe_code)]
    pub(super) struct MacOsControlObserver;

    #[allow(unsafe_code)]
    unsafe impl NSObjectProtocol for MacOsControlObserver {}

    #[allow(unsafe_code)]
    unsafe impl NSControlTextEditingDelegate for MacOsControlObserver {
        #[unsafe(method(controlTextDidBeginEditing:))]
        fn control_text_did_begin_editing(&self, _notification: &NSNotification) {
            self.trigger_wake();
        }

        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _notification: &NSNotification) {
            self.trigger_wake();
        }

        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, _notification: &NSNotification) {
            self.trigger_wake();
        }
    }

    #[allow(unsafe_code)]
    unsafe impl NSTextFieldDelegate for MacOsControlObserver {}

    #[allow(unsafe_code)]
    unsafe impl NSTextDelegate for MacOsControlObserver {
        #[unsafe(method(textDidBeginEditing:))]
        fn text_did_begin_editing(&self, _notification: &NSNotification) {
            self.trigger_wake();
        }

        #[unsafe(method(textDidChange:))]
        fn text_did_change(&self, _notification: &NSNotification) {
            self.trigger_wake();
        }

        #[unsafe(method(textDidEndEditing:))]
        fn text_did_end_editing(&self, _notification: &NSNotification) {
            self.trigger_wake();
        }
    }

    #[allow(unsafe_code)]
    unsafe impl NSTextViewDelegate for MacOsControlObserver {}

    #[allow(unsafe_code)]
    impl MacOsControlObserver {
        #[unsafe(method(onControlAction:))]
        fn on_control_action(&self, _sender: Option<&AnyObject>) {
            self.trigger_wake();
        }
    }
);

impl MacOsControlObserver {
    #[allow(unsafe_code)]
    pub(super) fn new(mtm: MainThreadMarker, wake: WakeSlot) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(ControlObserverIvars { wake });
        // SAFETY: `NSObject::init` is the designated initializer of superclass `NSObject`.
        unsafe { msg_send![super(this), init] }
    }

    fn trigger_wake(&self) {
        let cb = self.ivars().wake.try_borrow().ok().and_then(|c| c.clone());
        if let Some(wake) = cb {
            wake();
        }
    }
}
