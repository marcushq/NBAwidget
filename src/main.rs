#![windows_subsystem = "windows"]

// Everything the platforms share, written against `platform`, of which each has its own.
#[cfg(any(windows, target_os = "macos"))]
mod app;
#[cfg(any(windows, target_os = "macos"))]
mod logos;
#[cfg(any(windows, target_os = "macos"))]
mod panel;
#[cfg(any(windows, target_os = "macos"))]
mod worker;

#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod platform;
#[cfg(windows)]
#[path = "win/mod.rs"]
mod platform;

fn main() {
    #[cfg(any(windows, target_os = "macos"))]
    platform::shell::run();
    #[cfg(not(any(windows, target_os = "macos")))]
    eprintln!("NbaWidget only runs on Windows and macOS.");
}
