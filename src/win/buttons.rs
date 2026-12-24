//! Where the taskbar's buttons are. Windows 11 draws them itself, so only UI Automation, the interface for
//! screen readers, can tell. Called through COM by hand; everything is released right after use.

use super::taskbar::window_rect;
use super::util::wide;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

const AUTOMATION: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
const IAUTOMATION: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
const RECTANGLE: i32 = 30001;
const CONTROL_TYPE: i32 = 30003;
const DESCENDANTS: i32 = 4;
/// Button, check box, edit, split button.
const KINDS: [i32; 4] = [50000, 50002, 50004, 50031];

/// A COM object, released when dropped.
struct Object(*mut c_void);

impl Object {
    fn method(&self, index: usize) -> *const c_void {
        // SAFETY: every COM object starts with a pointer to its table of methods.
        unsafe { *(*(self.0 as *const *const *const c_void)).add(index) }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(self.method(2));
            release(self.0);
        }
    }
}

/// Calls the method at an index of the interface's table; its last parameter receives an object.
macro_rules! object {
    ($on:expr, $index:expr $(, $value:expr => $kind:ty)*) => {{
        let method: unsafe extern "system" fn(*mut c_void $(, $kind)*, *mut *mut c_void) -> i32 =
            std::mem::transmute($on.method($index));
        let mut result = null_mut();
        if method($on.0 $(, $value)*, &mut result) < 0 || result.is_null() {
            return None;
        }
        Object(result)
    }};
}

/// For the thread that will call `find`.
pub fn start() {
    unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
}

/// Left and right edges of everything on the taskbar that can be clicked.
pub fn find() -> Option<Vec<(i32, i32)>> {
    // SAFETY: the indexes and parameters follow UIAutomationClient.h, whose interfaces never change.
    unsafe {
        let taskbar = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        if taskbar.is_null() {
            return None;
        }
        let bar = window_rect(taskbar);
        let mut raw = null_mut();
        if CoCreateInstance(&AUTOMATION, null_mut(), CLSCTX_INPROC_SERVER, &IAUTOMATION, &mut raw) < 0 {
            return None;
        }
        let automation = Object(raw);
        let root = object!(automation, 6, taskbar => *mut c_void); // ElementFromHandle
        let cache = object!(automation, 20); // CreateCacheRequest
        let add: unsafe extern "system" fn(*mut c_void, i32) -> i32 = std::mem::transmute(cache.method(3)); // AddProperty
        if add(cache.0, RECTANGLE) < 0 || add(cache.0, CONTROL_TYPE) < 0 {
            return None;
        }
        let all = object!(automation, 21); // CreateTrueCondition
        let found = object!(root, 8, DESCENDANTS => i32, all.0 => *mut c_void, cache.0 => *mut c_void); // FindAllBuildCache

        let length: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = std::mem::transmute(found.method(3));
        let mut count = 0;
        length(found.0, &mut count);
        let mut buttons = vec![];
        for index in 0..count {
            let element = object!(found, 4, index => i32); // GetElement
            let kind: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = std::mem::transmute(element.method(53));
            let area: unsafe extern "system" fn(*mut c_void, *mut RECT) -> i32 = std::mem::transmute(element.method(75));
            let (mut control, mut r) = (0, RECT { left: 0, top: 0, right: 0, bottom: 0 });
            if kind(element.0, &mut control) >= 0 && area(element.0, &mut r) >= 0 && KINDS.contains(&control)
                && r.right > r.left && r.bottom > bar.top && r.top < bar.bottom
            {
                buttons.push((r.left, r.right));
            }
        }
        Some(buttons)
    }
}
