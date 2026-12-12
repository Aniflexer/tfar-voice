//! Callbacks into SQF: ExtensionCallback with name "tfar_voice".

use std::ffi::{CString, c_char, c_int};
use std::sync::Mutex;

pub type CallbackFn = unsafe extern "system" fn(*const c_char, *const c_char, *const c_char) -> c_int;

static CALLBACK: Mutex<Option<CallbackFn>> = Mutex::new(None);

pub const NAME: &str = "tfar_voice";

pub fn register(cb: CallbackFn) {
    *CALLBACK.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cb);
}

/// Raises ExtensionCallback [NAME, func, data]. data is SQF array text for parseSimpleArray.
pub fn emit(func: &str, data: &str) {
    let cb = *CALLBACK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(cb) = cb else {
        tracing::debug!(%func, "callback before registration, dropped");
        return;
    };
    let (Ok(n), Ok(f), Ok(d)) = (CString::new(NAME), CString::new(func), CString::new(data)) else {
        return;
    };
    // Arma's queue holds a limited number of callbacks; retry briefly when it's full.
    for _ in 0..50 {
        // SAFETY: the function pointer came from Arma's RVExtensionRegisterCallback and the
        // strings live until it returns.
        let r = unsafe { cb(n.as_ptr(), f.as_ptr(), d.as_ptr()) };
        if r >= 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    tracing::warn!(%func, "callback queue full, dropped");
}

/// Quotes a string for SQF ("" escapes).
#[must_use]
pub fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
