use nbacore::game::LocalTime;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSWorkspace};
use objc2_foundation::{NSString, NSTimeZone};
use std::path::PathBuf;

pub fn message_box(text: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(nbacore::brand::NAME));
    alert.setInformativeText(&NSString::from_str(text));
    alert.runModal();
}

/// Converts seconds since 1970 to the user's time zone, with the daylight saving of that date.
pub fn to_local(unix: i64) -> LocalTime {
    let time = local(unix);
    LocalTime {
        year: (time.tm_year + 1900) as u16, month: (time.tm_mon + 1) as u16, day: time.tm_mday as u16,
        hour: time.tm_hour as u16, minute: time.tm_min as u16,
    }
}

fn local(unix: i64) -> libc::tm {
    // SAFETY: both pointers are valid for the call, and all zeros is a valid `tm`.
    unsafe {
        let mut time = std::mem::zeroed();
        libc::localtime_r(&unix, &mut time);
        time
    }
}

pub fn now() -> (LocalTime, u16) {
    let unix = unix_now();
    (to_local(unix), local(unix).tm_sec as u16)
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// What to call the time zone that all times are shown in.
pub fn time_zone_name() -> &'static str {
    let name = NSTimeZone::localTimeZone().name().to_string();
    if ["Asia/Ho_Chi_Minh", "Asia/Saigon"].contains(&&*name) { "Giờ Việt Nam" } else { "Giờ địa phương" }
}

/// Off when the user has turned on "Reduce motion".
pub fn animations_on() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// A folder of ours in one of the user's Library.
pub fn library(folder: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library").join(folder)
}

/// Opens the program at login, through a file that launchd reads. The file is the single source of truth.
pub mod autostart {
    use super::*;
    const NAME: &str = if nbacore::brand::PUBLIC { "io.github.balltaskbar" } else { "io.github.nbawidget" };

    fn file() -> PathBuf {
        library("LaunchAgents").join(format!("{NAME}.plist"))
    }

    pub fn is_enabled() -> bool {
        file().exists()
    }

    pub fn set(enabled: bool) -> bool {
        let file = file();
        if !enabled {
            return std::fs::remove_file(file).is_ok();
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let path = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
        let text = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{NAME}</string>
<key>ProgramArguments</key><array><string>{path}</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
</dict></plist>
"#);
        file.parent().is_some_and(|folder| std::fs::create_dir_all(folder).is_ok()) && std::fs::write(file, text).is_ok()
    }

    /// Follows the program if the user has moved it since turning this on.
    pub fn refresh_path() {
        if is_enabled() {
            set(true);
        }
    }
}
