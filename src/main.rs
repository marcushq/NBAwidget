#![windows_subsystem = "windows"]

#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::app::run();
    #[cfg(not(windows))]
    eprintln!("NbaWidget only runs on Windows.");
}
