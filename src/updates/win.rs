//! WinSparkle's public C API. Its callbacks run on a separate thread.
use std::{
    ffi::{CString, OsString, c_char, c_int},
    os::windows::ffi::OsStringExt,
    process::Command,
    sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst},
};
use windows_core::{PCWSTR, w};

unsafe extern "C" {
    fn win_sparkle_set_eddsa_public_key(key: *const c_char) -> c_int;
    fn win_sparkle_set_app_details(company: PCWSTR, name: PCWSTR, version: PCWSTR);
    fn win_sparkle_set_app_build_version(build: PCWSTR);
    fn win_sparkle_set_appcast_url(url: *const c_char);
    fn win_sparkle_set_update_check_interval(seconds: c_int);
    fn win_sparkle_set_can_shutdown_callback(callback: extern "C" fn() -> c_int);
    fn win_sparkle_set_shutdown_request_callback(callback: extern "C" fn());
    fn win_sparkle_set_user_run_installer_callback(callback: unsafe extern "C" fn(PCWSTR) -> c_int);
    fn win_sparkle_init();
    fn win_sparkle_cleanup();
    fn win_sparkle_check_update_with_ui();
    fn win_sparkle_get_automatic_check_for_updates() -> c_int;
    fn win_sparkle_set_automatic_check_for_updates(enabled: c_int);
}

const IDLE: u8 = 0;
const RECORDING: u8 = 1;
const INSTALLING: u8 = 2;
static STATE: AtomicU8 = AtomicU8::new(IDLE);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static QUITTING: AtomicBool = AtomicBool::new(false);

extern "C" fn can_shutdown() -> c_int {
    (STATE.load(SeqCst) == IDLE).into()
}

extern "C" fn request_shutdown() {
    QUITTING.store(true, SeqCst);
}

pub(super) fn quitting() -> bool {
    QUITTING.load(SeqCst)
}

pub(super) fn recording(active: bool) -> bool {
    let (from, to) = if active {
        (IDLE, RECORDING)
    } else {
        (RECORDING, IDLE)
    };
    match STATE.compare_exchange(from, to, SeqCst, SeqCst) {
        Ok(_) => true,
        Err(current) => current == to,
    }
}

// WinSparkle verifies the installer signature before calling us. Never take
// arguments from the unsigned feed. Returning 0 would allow default execution.
unsafe extern "C" fn install(path: PCWSTR) -> c_int {
    if path.is_null()
        || !INSTALLED.load(SeqCst)
        || STATE
            .compare_exchange(IDLE, INSTALLING, SeqCst, SeqCst)
            .is_err()
    {
        return -1;
    }
    // SAFETY: WinSparkle supplies a NUL-terminated UTF-16 path for this call.
    let exe = OsString::from_wide(unsafe { path.as_wide() });
    if Command::new(exe)
        .args(["/SILENT", "/SP-", "/NORESTART", "/OPEN360UPDATE=1"])
        .spawn()
        .is_err()
    {
        STATE.store(IDLE, SeqCst);
        return -1;
    }
    1
}

pub(super) fn start() -> bool {
    let installed =
        std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").is_file());
    INSTALLED.store(installed, SeqCst);
    let channel = if env!("CARGO_PKG_VERSION_PRE").is_empty() {
        "stable"
    } else {
        "alpha"
    };
    let platform = if installed { "windows" } else { "portable" };
    let url = CString::new(format!(
        "https://verium-labs.github.io/open360/updates/{channel}/{platform}.xml"
    ))
    .unwrap();
    let key = CString::new(env!("OPEN360_WINDOWS_KEY")).unwrap();
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let version = wide(env!("CARGO_PKG_VERSION"));
    let build = wide(include_str!("../../packaging/build-number").trim());
    // SAFETY: the SDK copies the strings on configuration. All callbacks
    // have static lifetimes and share only atomics with the UI thread.
    unsafe {
        if win_sparkle_set_eddsa_public_key(key.as_ptr()) == 0 {
            return false;
        }
        win_sparkle_set_app_details(
            w!("Verium Labs"),
            w!("Open360 Link"),
            PCWSTR(version.as_ptr()),
        );
        win_sparkle_set_app_build_version(PCWSTR(build.as_ptr()));
        win_sparkle_set_appcast_url(url.as_ptr());
        win_sparkle_set_update_check_interval(86400);
        win_sparkle_set_can_shutdown_callback(can_shutdown);
        win_sparkle_set_shutdown_request_callback(request_shutdown);
        win_sparkle_set_user_run_installer_callback(install);
        win_sparkle_init();
    }
    true
}

pub(super) fn cleanup() {
    unsafe { win_sparkle_cleanup() }
}
pub(super) fn check() {
    unsafe { win_sparkle_check_update_with_ui() }
}
pub(super) fn automatic() -> bool {
    unsafe { win_sparkle_get_automatic_check_for_updates() != 0 }
}
pub(super) fn set_automatic(enabled: bool) {
    unsafe { win_sparkle_set_automatic_check_for_updates(enabled.into()) }
}

#[test]
fn recording_and_install_are_mutually_exclusive() {
    assert!(recording(true));
    assert!(recording(true));
    assert_eq!(can_shutdown(), 0);
    assert!(
        STATE
            .compare_exchange(IDLE, INSTALLING, SeqCst, SeqCst)
            .is_err()
    );
    assert!(recording(false));
    assert_eq!(can_shutdown(), 1);
    STATE
        .compare_exchange(IDLE, INSTALLING, SeqCst, SeqCst)
        .unwrap();
    assert!(!recording(true));
    assert!(!recording(false));
    assert_eq!(STATE.swap(IDLE, SeqCst), INSTALLING);
}
