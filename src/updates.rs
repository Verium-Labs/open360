//! Native update dialogs only ship in packaged builds.
#![allow(unsafe_code)]
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as platform;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as platform;

static READY: OnceLock<bool> = OnceLock::new();

pub fn start(_quit: impl Fn() + 'static) {
    READY.get_or_init(platform::start);
    #[cfg(windows)]
    if ready() {
        // WinSparkle requests shutdown from its own thread. Quit on the UI thread.
        nsh_core::prelude::set_interval(std::time::Duration::from_millis(250), move || {
            if win::quitting() {
                _quit();
            }
        });
    }
}

pub fn ready() -> bool {
    READY.get().copied().unwrap_or(false)
}

pub fn recording(active: bool) -> bool {
    !ready() || platform::recording(active)
}

pub fn check() {
    platform::check();
}

pub fn automatic() -> bool {
    platform::automatic()
}

pub fn toggle() {
    platform::set_automatic(!automatic());
}

#[cfg(windows)]
pub fn cleanup() {
    if ready() {
        win::cleanup();
    }
}
