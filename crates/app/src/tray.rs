//! Tray icon, its menu, and the main message loop.

use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{
    IsUserAnAdmin, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SMTO_ABORTIFHUNG,
    SW_SHOWNORMAL, SendMessageTimeoutW, SetForegroundWindow, SetMenuDefaultItem, TPM_BOTTOMALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP,
    WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED, WM_USER, WNDCLASSW,
};

use crate::messages::*;
use crate::settings::Settings;
use crate::win::{copy_wide, wide};
use crate::{admin_task, autostart, hook, icon, process, state, update};

const ICON_ID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_SWITCHED: u32 = WM_APP + 2;
/// Left click, or Enter/Space when the icon has keyboard focus.
const NIN_SELECT: u32 = WM_USER;
const NIN_KEYSELECT: u32 = WM_USER + 1;

const CMD_TOGGLE: usize = 1;
const CMD_TELEX: usize = 2;
const CMD_SIMPLE_TELEX: usize = 3;
const CMD_MODERN: usize = 4;
const CMD_CLASSIC: usize = 5;
const CMD_ELEVATE: usize = 6;
const CMD_EXIT: usize = 7;
const CMD_AUTOSTART: usize = 8;
const CMD_ADMIN_AUTOSTART: usize = 9;
const CMD_SETTINGS: usize = 10;

/// Broadcast by Explorer when it (re)creates the taskbar.
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

pub fn run() {
    unsafe {
        let name = wide(TRAY_CLASS);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        // A hidden top-level window: message-only ones get no broadcasts.
        let window = CreateWindowExW(
            0,
            name.as_ptr(),
            wide("Gõ Việt").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if window.is_null() {
            return;
        }
        update::clean_up();
        state::reload();
        // The settings window runs without administrator rights.
        for message in [
            WM_RELOAD,
            WM_TOGGLE,
            WM_QUERY,
            WM_PAUSE_SHORTCUTS,
            WM_HAND_OVER,
        ] {
            ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, null_mut());
        }
        add_icon(window);
        hook::start(window, WM_SWITCHED);
        admin_task::refresh();
        post(SETTINGS_CLASS, WM_REFRESH, 0, 0);
        if let Some(name) = process::other_input_method() {
            warn(
                window,
                &format!("{name} đang chạy"),
                &format!("Hãy thoát {name} để hai bộ gõ không làm lẫn chữ của nhau."),
            );
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_TRAY => match lparam as u32 & 0xFFFF {
                NIN_SELECT | NIN_KEYSELECT => toggle(window),
                WM_CONTEXTMENU => show_menu(window),
                _ => {}
            },
            WM_TOGGLE => toggle(window),
            WM_SWITCHED => switched(window),
            WM_DPICHANGED => refresh_icon(window),
            WM_QUERY => {
                return if state::enabled() {
                    ANSWER_ON
                } else {
                    ANSWER_OFF
                };
            }
            WM_PAUSE_SHORTCUTS => state::pause_shortcuts(if wparam == 1 { lparam } else { 0 }),
            WM_RELOAD => {
                state::reload();
                if wparam == 1 {
                    admin_task::refresh();
                }
            }
            WM_HAND_OVER => {
                DestroyWindow(window);
            }
            WM_CLOSE => {
                post(SETTINGS_CLASS, WM_CLOSE, 0, 0);
                DestroyWindow(window);
            }
            WM_DESTROY => {
                Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
                PostQuitMessage(0);
            }
            _ if Some(&message) == TASKBAR_CREATED.get() => add_icon(window),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = ICON_ID;
    data
}

unsafe fn update_icon(window: HWND, action: u32) {
    let vietnamese = state::enabled();
    let mut data = icon_data(window);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    copy_wide(
        &mut data.szTip,
        if vietnamese {
            "Gõ Việt: tiếng Việt (Ctrl + Shift để đổi)"
        } else {
            "Gõ Việt: tiếng Anh (Ctrl + Shift để đổi)"
        },
    );
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        data.hIcon = icon::create(vietnamese, size);
        Shell_NotifyIconW(action, &data);
        // The shell keeps its own copy.
        DestroyIcon(data.hIcon);
    }
}

unsafe fn add_icon(window: HWND) {
    unsafe {
        update_icon(window, NIM_ADD);
        let mut data = icon_data(window);
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
}

unsafe fn refresh_icon(window: HWND) {
    unsafe { update_icon(window, NIM_MODIFY) };
}

unsafe fn warn(window: HWND, title: &str, text: &str) {
    let mut data = icon_data(window);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_WARNING;
    copy_wide(&mut data.szInfoTitle, title);
    copy_wide(&mut data.szInfo, text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

unsafe fn show_menu(window: HWND) {
    let settings = state::settings();
    let elevated = unsafe { IsUserAnAdmin() } != 0;
    let checked = |on: bool| if on { MF_CHECKED } else { 0 };
    let (simple, classic) = (settings.simple_telex, settings.classic_tones);
    let command = unsafe {
        let menu = CreatePopupMenu();
        let item = |flags, id, text: &str| {
            AppendMenuW(menu, MF_STRING | flags, id, wide(text).as_ptr());
        };
        let separator = || {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        };
        item(
            checked(state::enabled()),
            CMD_TOGGLE,
            "Gõ tiếng Việt\tCtrl + Shift",
        );
        item(0, CMD_SETTINGS, "Cài đặt và gõ tắt…");
        separator();
        item(checked(!simple), CMD_TELEX, "Telex");
        item(checked(simple), CMD_SIMPLE_TELEX, "Telex đơn giản");
        separator();
        item(
            checked(!classic),
            CMD_MODERN,
            "Đặt dấu kiểu mới (hoà, thuý)",
        );
        item(checked(classic), CMD_CLASSIC, "Đặt dấu kiểu cũ (hòa, thúy)");
        separator();
        item(
            if admin_task::is_enabled() {
                MF_GRAYED
            } else {
                checked(autostart::is_enabled())
            },
            CMD_AUTOSTART,
            "Khởi động cùng Windows",
        );
        item(
            checked(admin_task::is_enabled()),
            CMD_ADMIN_AUTOSTART,
            "Khởi động cùng Windows, quyền Administrator",
        );
        separator();
        if elevated {
            item(MF_GRAYED, CMD_ELEVATE, "Đang chạy với quyền Administrator");
        } else {
            item(0, CMD_ELEVATE, "Chạy lại với quyền Administrator");
        }
        item(0, CMD_EXIT, "Thoát");
        SetMenuDefaultItem(menu, CMD_TOGGLE as u32, 0);

        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Without this the menu stays open when the user clicks elsewhere.
        SetForegroundWindow(window);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            at.x,
            at.y,
            0,
            window,
            null(),
        );
        DestroyMenu(menu);
        command as usize
    };
    match command {
        CMD_TOGGLE => unsafe { toggle(window) },
        CMD_SETTINGS => {
            if !process::launch_settings() {
                unsafe {
                    warn(
                        window,
                        "Chưa mở được cài đặt",
                        "Hãy thoát Gõ Việt, mở lại rồi thử lần nữa.",
                    )
                };
            }
        }
        CMD_TELEX => save(window, |s| s.simple_telex = false),
        CMD_SIMPLE_TELEX => save(window, |s| s.simple_telex = true),
        CMD_MODERN => save(window, |s| s.classic_tones = false),
        CMD_CLASSIC => save(window, |s| s.classic_tones = true),
        CMD_AUTOSTART => {
            if !autostart::set_enabled(!autostart::is_enabled()) {
                unsafe {
                    warn(
                        window,
                        "Chưa đổi được cài đặt",
                        "Windows không cho ghi mục khởi động cùng máy. Hãy thử lại.",
                    )
                };
            }
        }
        CMD_ADMIN_AUTOSTART => unsafe { toggle_admin_autostart(window) },
        CMD_ELEVATE => unsafe { restart_elevated(window) },
        CMD_EXIT => unsafe {
            PostMessageW(window, WM_CLOSE, 0, 0);
        },
        _ => {}
    }
}

/// Windows hides keystrokes in elevated programs from normal ones, so typing
/// there requires running elevated too. The user confirms through UAC.
unsafe fn restart_elevated(window: HWND) {
    let Ok(path) = std::env::current_exe() else {
        return;
    };
    let path = wide(&path.to_string_lossy());
    unsafe {
        let result = ShellExecuteW(
            window,
            wide("runas").as_ptr(),
            path.as_ptr(),
            wide(crate::RESTART_FLAG).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        );
        // Values above 32 mean success; declining UAC keeps this instance.
        if result as usize > 32 {
            DestroyWindow(window);
        }
    }
}

unsafe fn toggle_admin_autostart(window: HWND) {
    let enable = !admin_task::is_enabled();
    let ok = admin_task::set_enabled(window, enable);
    unsafe {
        if !ok {
            warn(
                window,
                "Chưa đổi được cài đặt",
                "Hãy chọn lại và bấm Yes khi Windows hỏi quyền Administrator.",
            );
        } else if enable {
            if autostart::is_enabled() {
                autostart::set_enabled(false);
            }
            // The installed copy is waiting to take over.
            DestroyWindow(window);
        }
    }
}

unsafe fn toggle(window: HWND) {
    state::toggle_enabled();
    unsafe { switched(window) };
}

/// The language changed: update everything that shows it.
unsafe fn switched(window: HWND) {
    unsafe { refresh_icon(window) };
    post(SETTINGS_CLASS, WM_REFRESH, 0, 0);
}

fn save(window: HWND, change: impl FnOnce(&mut Settings)) {
    if state::update(change).is_err() {
        unsafe {
            warn(
                window,
                "Chưa lưu được cài đặt",
                "Thay đổi chỉ có tác dụng đến khi thoát Gõ Việt.",
            )
        };
    }
    post(SETTINGS_CLASS, WM_REFRESH, 0, 0);
}

/// Asks the running tray program, from another process, whether Vietnamese is
/// on. `None` if it is not running or does not answer.
pub fn ask_vietnamese() -> Option<bool> {
    let tray = find(TRAY_CLASS)?;
    let mut answer = 0;
    unsafe { SendMessageTimeoutW(tray, WM_QUERY, 0, 0, SMTO_ABORTIFHUNG, 500, &mut answer) };
    match answer as isize {
        ANSWER_ON => Some(true),
        ANSWER_OFF => Some(false),
        _ => None,
    }
}
