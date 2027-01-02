//! macOS `LocalAuthentication.framework` (`LAContext`) biometric probe and authentication
//! (zero subprocesses).

#![allow(unsafe_code)]

use std::ptr;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use block2::RcBlock;
use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, BiometricKind,
    OsCapabilityError, OsCapabilityResult,
};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::NSString;

use super::{map_macos_biometry_type, map_macos_la_error};

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

const LA_POLICY_BIOMETRICS: isize = 1;
const LA_POLICY_DEVICE_OWNER: isize = 2;
const LA_ERROR_BIOMETRY_NOT_ENROLLED: isize = -7;

struct LaContextOwned(*mut AnyObject);

impl LaContextOwned {
    fn new() -> Option<Self> {
        let cls = AnyClass::get(c"LAContext")?;
        let ctx: *mut AnyObject = unsafe { msg_send![cls, new] };
        if ctx.is_null() { None } else { Some(Self(ctx)) }
    }
}

impl Drop for LaContextOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _: () = msg_send![self.0, invalidate];
                let _: () = msg_send![self.0, release];
            }
        }
    }
}

pub fn availability() -> OsCapabilityResult<BiometricAvailability> {
    autoreleasepool(|_| {
        let Some(ctx) = LaContextOwned::new() else {
            return Ok(BiometricAvailability::unavailable(
                "LocalAuthentication framework unavailable",
            ));
        };
        unsafe {
            let mut err_bio: *mut AnyObject = ptr::null_mut();
            let can_bio: Bool = msg_send![
                ctx.0,
                canEvaluatePolicy: LA_POLICY_BIOMETRICS,
                error: &mut err_bio
            ];
            let mut err_owner: *mut AnyObject = ptr::null_mut();
            let can_owner: Bool = msg_send![
                ctx.0,
                canEvaluatePolicy: LA_POLICY_DEVICE_OWNER,
                error: &mut err_owner
            ];
            let biometry_raw: isize = msg_send![ctx.0, biometryType];
            let kind = map_macos_biometry_type(biometry_raw);
            let bio_err_code = if !can_bio.as_bool() && !err_bio.is_null() {
                let code: isize = msg_send![err_bio, code];
                Some(code)
            } else {
                None
            };
            let enrolled = can_bio.as_bool()
                && kind != BiometricKind::None
                && bio_err_code != Some(LA_ERROR_BIOMETRY_NOT_ENROLLED);
            let reason = bio_err_code.map(|code| format!("LAError={code}"));

            Ok(BiometricAvailability {
                available: can_bio.as_bool(),
                enrolled,
                kind: if kind != BiometricKind::None {
                    kind
                } else if can_owner.as_bool() {
                    BiometricKind::DeviceCredential
                } else {
                    BiometricKind::None
                },
                fallback_available: can_owner.as_bool(),
                reason,
            })
        }
    })
}

pub fn authenticate(request: &BiometricAuthRequest) -> OsCapabilityResult<BiometricAuthResult> {
    let policy = if request.allow_device_credential_fallback {
        LA_POLICY_DEVICE_OWNER
    } else {
        LA_POLICY_BIOMETRICS
    };

    autoreleasepool(|_| {
        let Some(ctx) = LaContextOwned::new() else {
            return Err(OsCapabilityError::Unavailable);
        };
        unsafe {
            if let Some(cancel) = request
                .cancel_label
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                let ns_cancel = NSString::from_str(cancel);
                let _: () = msg_send![ctx.0, setLocalizedCancelTitle: &*ns_cancel];
            }

            let mut pre_err: *mut AnyObject = ptr::null_mut();
            let can_eval: Bool = msg_send![ctx.0, canEvaluatePolicy: policy, error: &mut pre_err];
            if !can_eval.as_bool() {
                return if !pre_err.is_null() {
                    let code: isize = msg_send![pre_err, code];
                    Err(map_macos_la_error(code))
                } else {
                    Err(OsCapabilityError::Unavailable)
                };
            }

            let biometry_raw: isize = msg_send![ctx.0, biometryType];
            let detected = map_macos_biometry_type(biometry_raw);
            let used_kind = if detected != BiometricKind::None {
                detected
            } else if request.allow_device_credential_fallback {
                BiometricKind::DeviceCredential
            } else {
                BiometricKind::None
            };

            let slot = Arc::new((
                Mutex::new(None::<OsCapabilityResult<BiometricAuthResult>>),
                Condvar::new(),
            ));
            let slot_tx = Arc::clone(&slot);
            let reply_block = RcBlock::new(move |success: Bool, error: *mut AnyObject| {
                let outcome = if success.as_bool() {
                    Ok(BiometricAuthResult {
                        authenticated: true,
                        used_kind,
                    })
                } else if !error.is_null() {
                    let code: isize = msg_send![error, code];
                    Err(map_macos_la_error(code))
                } else {
                    Err(OsCapabilityError::Denied)
                };
                let mut guard = slot_tx.0.lock().unwrap_or_else(|e| e.into_inner());
                *guard = Some(outcome);
                slot_tx.1.notify_one();
            });

            let ns_reason = NSString::from_str(&request.reason);
            let _: () = msg_send![
                ctx.0,
                evaluatePolicy: policy,
                localizedReason: &*ns_reason,
                reply: &*reply_block
            ];

            let mut guard = slot.0.lock().unwrap_or_else(|e| e.into_inner());
            let timeout = Duration::from_secs(120);
            while guard.is_none() {
                let (next, wait_res) = slot
                    .1
                    .wait_timeout(guard, timeout)
                    .unwrap_or_else(|e| e.into_inner());
                guard = next;
                if wait_res.timed_out() {
                    break;
                }
            }
            guard.take().unwrap_or(Err(OsCapabilityError::Cancelled))
        }
    })
}
