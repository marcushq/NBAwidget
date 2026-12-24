use nbacore::game::LocalTime;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Time::{GetDynamicTimeZoneInformation, FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime, DYNAMIC_TIME_ZONE_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

pub fn register_class(name: &str, procedure: WNDPROC, background: HBRUSH) {
    let name = wide(name);
    unsafe {
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: procedure,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance(),
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: background,
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
        };
        RegisterClassW(&class);
    }
}
type HBRUSH = windows_sys::Win32::Graphics::Gdi::HBRUSH;

/// Signed coordinates packed in a mouse message.
pub fn point(lparam: LPARAM) -> (i32, i32) {
    (lparam as u16 as i16 as i32, (lparam >> 16) as u16 as i16 as i32)
}

pub fn message_box(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(nbacore::brand::NAME).as_ptr(), MB_ICONWARNING) };
}

fn local(time: &SYSTEMTIME) -> LocalTime {
    LocalTime { year: time.wYear, month: time.wMonth, day: time.wDay, hour: time.wHour, minute: time.wMinute }
}

pub fn now() -> (LocalTime, u16) {
    unsafe {
        let mut time = std::mem::zeroed();
        GetLocalTime(&mut time);
        (local(&time), time.wSecond)
    }
}

/// Converts seconds since 1970 to the user's time zone, with the daylight saving of that date.
pub fn to_local(unix: i64) -> LocalTime {
    unsafe {
        let ticks = ((unix + 11_644_473_600) * 10_000_000) as u64;
        let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut result) = (std::mem::zeroed(), std::mem::zeroed());
        FileTimeToSystemTime(&file_time, &mut utc);
        SystemTimeToTzSpecificLocalTime(null(), &utc, &mut result);
        local(&result)
    }
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// What to call the time zone that all times are shown in.
pub fn time_zone_name() -> &'static str {
    let mut zone = unsafe { std::mem::zeroed::<DYNAMIC_TIME_ZONE_INFORMATION>() };
    unsafe { GetDynamicTimeZoneInformation(&mut zone) };
    let key = String::from_utf16_lossy(&zone.TimeZoneKeyName);
    // Windows' name for Bangkok, Hanoi and Jakarta.
    if key.starts_with("SE Asia Standard Time") { "Giờ Việt Nam" } else { "Giờ địa phương" }
}

/// Windows' light or dark setting for the taskbar and its popups.
pub fn system_is_dark() -> bool {
    let (mut value, mut size) = (0u32, 4u32);
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("SystemUsesLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    status != ERROR_SUCCESS || value == 0
}

/// Off when the user has turned off "Animation effects" in Windows.
pub fn animations_on() -> bool {
    let mut on = 0i32;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    on != 0
}

/// Lets the menu follow Windows' dark mode. Not documented, but the only way short of drawing the menu ourselves;
/// where it is missing, the menu just stays light.
pub fn allow_dark_menus() {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const ALLOW_DARK: i32 = 1;
    unsafe {
        let library = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if let Some(function) = GetProcAddress(library, SET_PREFERRED_APP_MODE as *const u8) {
            let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(function);
            set_mode(ALLOW_DARK);
        }
    }
}

/// Start with Windows, for the current user only. The registry is the single source of truth.
pub mod autostart {
    use super::*;
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = nbacore::brand::ID;

    pub fn is_enabled() -> bool {
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(NAME).as_ptr(), RRF_RT_REG_SZ,
                null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS
        }
    }

    pub fn set(enabled: bool) -> bool {
        unsafe {
            if !enabled {
                return RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(NAME).as_ptr()) == ERROR_SUCCESS;
            }
            let Ok(exe) = std::env::current_exe() else { return false };
            let command = wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(NAME).as_ptr(), REG_SZ,
                command.as_ptr().cast(), (command.len() * 2) as u32) == ERROR_SUCCESS
        }
    }

    /// Follows the exe if the user has moved it since turning this on.
    pub fn refresh_path() {
        if is_enabled() {
            set(true);
        }
    }
}
