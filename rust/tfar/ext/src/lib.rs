//! tfar_voice_x64.dll: voice for Task Force Arrowhead Radio without TeamSpeak.
//!
//! - "tfar_voice" callExtension "<TFAR plugin command>" (RVExtension): the protocol TFAR's SQF
//!   speaks to task_force_radio_pipe, answered by a port of the TeamSpeak plugin.
//! - "tfar_voice" callExtension ["group:command", [args]] (RVExtensionArgs): voice connection,
//!   microphone settings, and on the server the hosted voice server.

pub mod args;
pub mod callback;
pub mod dsp;
pub mod host;
pub mod plugin;
pub mod runtime;
#[cfg(feature = "client")]
pub mod voice;

use std::ffi::{CStr, c_char, c_int};
use std::panic::AssertUnwindSafe;

use args::Args;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn write_out(output: *mut c_char, size: c_int, s: &str) {
    if output.is_null() || size <= 0 {
        return;
    }
    let max = (size as usize).saturating_sub(1);
    let mut n = s.len().min(max);
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    // SAFETY: Arma gives a buffer of size bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), output.cast::<u8>(), n);
        *output.add(n) = 0;
    }
}

fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: Arma passes NUL-terminated strings.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// A TFAR plugin command (task_force_radio_pipe protocol).
#[must_use]
pub fn pipe_call(input: &str) -> String {
    let (answer, actions) = plugin::commands::call(input);
    #[cfg(feature = "client")]
    {
        voice::start_ticker();
        voice::apply(actions);
    }
    #[cfg(not(feature = "client"))]
    drop(actions);
    answer
}

/// A typed command. Ok -> (answer, 0), Err -> (message, 1).
pub fn command(function: &str, a: &Args) -> Result<String, String> {
    match function {
        "version" => Ok(VERSION.into()),
        "init" => {
            runtime::init_logging();
            tracing::info!(version = VERSION, "TFAR voice extension initialised");
            Ok(VERSION.into())
        }
        "server:start" => host::start(a.f32(0)? as u16, a.str(1)?),
        "server:stop" => Ok(host::stop()),
        "authority:token" => host::token(a.str(0)?),
        "authority:remove" => host::remove(a.str(0)?),
        "authority:status" => Ok(host::status()),
        #[cfg(feature = "client")]
        c => client_command(c, a),
        #[cfg(not(feature = "client"))]
        c => Err(format!("unknown command {c}")),
    }
}

#[cfg(feature = "client")]
fn client_command(function: &str, a: &Args) -> Result<String, String> {
    match function {
        "voice:connect" => voice::connect(a.str(0)?, a.str(1)?, a.str(2)?),
        "voice:disconnect" => Ok(voice::disconnect()),
        "voice:status" => Ok(voice::status()),
        "voice:stats" => Ok(voice::stats()),
        "vox:settings" => voice::vox_settings(a.str(0)?, a.f32(1)?, a.f32(2)?),
        "vox:ptt" => Ok(voice::vox_ptt(a.bool(0)?)),
        "vox:mute" => Ok(voice::vox_mute(a.bool(0)?)),
        "vox:noise" => Ok(voice::vox_noise(a.bool(0)?, a.bool(1)?)),
        "vox:quality" => voice::vox_quality(a.f32(0)? as u8),
        "vox:agc" => Ok(voice::vox_agc(a.bool(0)?, a.f32(1)?, a.f32(2)?)),
        "audio:devices" => Ok(voice::audio_devices()),
        "audio:select" => Ok(voice::audio_select(a.str(0)?, a.str(1)?)),
        "audio:level" => Ok(voice::audio_level()),
        "audio:monitor" => Ok(voice::audio_monitor(a.bool(0)?)),
        "plugin:ingame" => {
            let st = plugin::state();
            Ok(format!("[{},{},{}]", st.in_game, st.alive, callback::q(&st.my_nick)))
        }
        c => Err(format!("unknown command {c}")),
    }
}

/// # Safety
/// Called by Arma with a valid output buffer.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RVExtensionVersion(output: *mut c_char, output_size: c_int) {
    write_out(output, output_size, VERSION);
}

/// # Safety
/// Called by Arma with a valid output buffer and input string.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RVExtension(output: *mut c_char, output_size: c_int, function: *const c_char) {
    let input = cstr(function);
    let answer = std::panic::catch_unwind(AssertUnwindSafe(|| pipe_call(&input))).unwrap_or_else(|_| {
        tracing::error!(%input, "panic in plugin command");
        "FAIL".into()
    });
    write_out(output, output_size, &answer);
}

/// # Safety
/// Called by Arma with a valid output buffer, function name and argc argument strings.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RVExtensionArgs(
    output: *mut c_char,
    output_size: c_int,
    function: *const c_char,
    argv: *const *const c_char,
    argc: c_int,
) -> c_int {
    let function = cstr(function);
    let mut list = Vec::new();
    if !argv.is_null() {
        for i in 0..argc.max(0) as usize {
            // SAFETY: Arma passes argc pointers.
            list.push(cstr(unsafe { *argv.add(i) }));
        }
    }
    let a = Args(list);
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| command(&function, &a)))
        .unwrap_or_else(|_| Err("panic".into()));
    match result {
        Ok(s) => {
            write_out(output, output_size, &s);
            0
        }
        Err(e) => {
            tracing::warn!(%function, error = %e, "command failed");
            write_out(output, output_size, &e);
            1
        }
    }
}

/// # Safety
/// Called by Arma with its callback function.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RVExtensionRegisterCallback(cb: callback::CallbackFn) {
    callback::register(cb);
}
