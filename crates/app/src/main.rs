//! Tray application: a global keyboard hook feeding the Telex engine.
#![windows_subsystem = "windows"]

mod admin_task;
mod autostart;
mod dialog;
mod download;
mod hook;
mod hotkey;
mod icon;
mod keycap;
mod messages;
mod output;
mod process;
mod settings;
mod settings_window;
mod state;
mod tray;
mod update;
mod win;

use windows_sys::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

/// Passed when the app relaunches itself: wait for the old instance to exit.
pub const RESTART_FLAG: &str = "--restart";
/// Started by Windows at sign-in: never open a window.
pub const STARTUP_FLAG: &str = "--startup";
/// Opens the settings window instead of the tray program.
pub const SETTINGS_FLAG: &str = "--settings";
/// With `SETTINGS_FLAG`: the window reopens after an update.
pub const UPDATED_FLAG: &str = "--updated";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, user] = &args[..]
        && (flag == admin_task::INSTALL_FLAG || flag == admin_task::REMOVE_FLAG)
    {
        std::process::exit(admin_task::run_helper(flag, user));
    }
    match &args[..] {
        [flag, version] if flag == update::SELF_CHECK_FLAG => {
            std::process::exit(i32::from(version != update::VERSION));
        }
        [flag, folder] if flag == update::INSTALL_FLAG => {
            std::process::exit(update::run_helper(folder));
        }
        _ => {}
    }
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if args.iter().any(|arg| arg == SETTINGS_FLAG) {
        settings_window::run(args.iter().any(|arg| arg == UPDATED_FLAG));
        return;
    }
    let restarting = args.iter().any(|arg| arg == RESTART_FLAG);
    let at_startup = args.iter().any(|arg| arg == STARTUP_FLAG);
    if !acquire_single_instance(if restarting { 10_000 } else { 0 }) {
        // Opening the program again is a request to see something.
        if !restarting && !at_startup {
            process::launch_settings();
        }
        return;
    }
    tray::run();
}

/// The mutex handle is deliberately kept open until the process exits.
fn acquire_single_instance(wait_ms: u32) -> bool {
    let name = win::wide("Local\\GoViet.SingleInstance");
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        // Null also covers an elevated instance that we may not open.
        !mutex.is_null()
            && matches!(
                WaitForSingleObject(mutex, wait_ms),
                WAIT_OBJECT_0 | WAIT_ABANDONED
            )
    }
}
