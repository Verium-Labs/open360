#![deny(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod app;
mod camera;
#[cfg(test)]
mod hardware_tests;
mod i18n;
mod preferences;
mod presets;
mod settings;
mod ui;
#[cfg(updater)]
mod updates;

fn main() -> std::process::ExitCode {
    let result = ui::run();
    #[cfg(all(windows, updater))]
    updates::cleanup();
    result
}
