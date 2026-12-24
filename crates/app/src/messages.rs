//! Window classes and messages shared by the tray and settings processes.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};

use crate::win::wide;

pub const TRAY_CLASS: &str = "GoViet.Tray";
pub const SETTINGS_CLASS: &str = "GoViet.Settings";

// Sent to the tray.
/// Settings changed on disk. wparam 1: the admin start-up task changed too.
pub const WM_RELOAD: u32 = WM_APP + 3;
pub const WM_TOGGLE: u32 = WM_APP + 4;
/// Returns `ANSWER_ON` or `ANSWER_OFF`; zero means nobody answered.
pub const WM_QUERY: u32 = WM_APP + 5;
/// wparam 1: do not expand shortcuts in window lparam; 0: expand again.
pub const WM_PAUSE_SHORTCUTS: u32 = WM_APP + 6;
/// Exit but leave the settings window open: another instance takes over.
pub const WM_HAND_OVER: u32 = WM_APP + 7;

pub const ANSWER_ON: isize = 1;
pub const ANSWER_OFF: isize = 2;

// Sent to the settings window.
pub const WM_REFRESH: u32 = WM_APP + 20;

pub fn find(class: &str) -> Option<HWND> {
    let window = unsafe { FindWindowW(wide(class).as_ptr(), std::ptr::null()) };
    (!window.is_null()).then_some(window)
}

pub fn post(class: &str, message: u32, wparam: usize, lparam: isize) {
    if let Some(window) = find(class) {
        unsafe { PostMessageW(window, message, wparam, lparam) };
    }
}
