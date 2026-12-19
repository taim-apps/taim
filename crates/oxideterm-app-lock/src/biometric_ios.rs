use anyhow::Result;
use objc2::{class, msg_send, runtime::AnyObject};
use objc2_foundation::{NSError, NSString};
use std::sync::mpsc;

use crate::{BiometricAvailability, BiometricOutcome};

// LAPolicy.deviceOwnerAuthentication：Face ID / Touch ID 失败后由系统接设备口令。
const DEVICE_OWNER_AUTHENTICATION_POLICY: i64 = 2;
const LA_ERROR_USER_CANCEL: isize = -2;
const LA_ERROR_SYSTEM_CANCEL: isize = -4;
const LA_ERROR_APP_CANCEL: isize = -9;
const LA_ERROR_PASSCODE_NOT_SET: isize = -6;

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

/// LAContext 由本模块创建；回调结束后释放，凭据不会越过本模块边界。
fn new_context() -> Option<*mut AnyObject> {
    let context: *mut AnyObject = unsafe { msg_send![class!(LAContext), new] };
    if context.is_null() {
        None
    } else {
        Some(context)
    }
}

fn can_evaluate(context: *mut AnyObject) -> bool {
    unsafe {
        let mut error: *mut NSError = std::ptr::null_mut();
        let available: objc2::runtime::Bool = msg_send![
            context,
            canEvaluatePolicy: DEVICE_OWNER_AUTHENTICATION_POLICY,
            error: &mut error
        ];
        available.as_bool()
    }
}

pub(super) fn availability() -> BiometricAvailability {
    let Some(context) = new_context() else {
        return BiometricAvailability::Unavailable;
    };
    let available = can_evaluate(context);
    unsafe {
        let _: () = msg_send![context, release];
    }
    if available {
        BiometricAvailability::Available
    } else {
        BiometricAvailability::Unavailable
    }
}

pub(super) fn authenticate(
    reason: &str,
    _native_window_handle: Option<isize>,
) -> Result<BiometricOutcome> {
    let Some(context) = new_context() else {
        anyhow::bail!("failed to create the iOS biometric authentication context");
    };
    if !can_evaluate(context) {
        unsafe {
            let _: () = msg_send![context, release];
        }
        return Ok(BiometricOutcome::Unavailable);
    }

    let (sender, receiver) = mpsc::channel();
    let reason = NSString::from_str(reason);
    let reply = block2::RcBlock::new(move |success: objc2::runtime::Bool, error: *mut NSError| {
        let outcome = if success.as_bool() {
            BiometricOutcome::Verified
        } else if error.is_null() {
            BiometricOutcome::Failed
        } else {
            let code: isize = unsafe { msg_send![error, code] };
            if matches!(
                code,
                LA_ERROR_USER_CANCEL
                    | LA_ERROR_SYSTEM_CANCEL
                    | LA_ERROR_APP_CANCEL
                    | LA_ERROR_PASSCODE_NOT_SET
            ) {
                BiometricOutcome::Canceled
            } else {
                BiometricOutcome::Failed
            }
        };
        let _ = sender.send(outcome);
    });

    unsafe {
        let _: () = msg_send![
            context,
            evaluatePolicy: DEVICE_OWNER_AUTHENTICATION_POLICY,
            localizedReason: &*reason,
            reply: &*reply
        ];
    }
    let outcome = receiver.recv()?;
    // 回调已返回，context 不再被 UIKit 持有。
    unsafe {
        let _: () = msg_send![context, release];
    }
    Ok(outcome)
}
