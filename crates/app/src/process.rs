//! Looks up process names.

use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessWithTokenW, OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, STARTUPINFOW,
};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

use crate::messages::{TRAY_CLASS, find};
use crate::win::{from_wide, wide};

/// Lowercase file name of the program that owns a window, e.g. "excel.exe".
pub fn window_program(window: HWND) -> Option<String> {
    let path = program_path(window)?;
    Some(path.file_name()?.to_str()?.to_lowercase())
}

pub fn window_process(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn program_path(window: HWND) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, window_process(window));
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| from_wide(&path[..len as usize]).into())
    }
}

/// Name of another Vietnamese input method that is running, if any.
pub fn other_input_method() -> Option<&'static str> {
    const KNOWN: &[(&str, &str)] = &[
        ("evkey", "EVKey"),
        ("unikey", "UniKey"),
        ("openkey", "OpenKey"),
    ];
    let mut found = None;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more && found.is_none() {
            let name = from_wide(&entry.szExeFile).to_lowercase();
            found = KNOWN
                .iter()
                .find(|(prefix, _)| name.starts_with(prefix))
                .map(|(_, title)| *title);
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    found
}

/// Opens the settings window with normal rights even from an elevated tray: file
/// dialogs load other programs' extensions, which must not become administrator.
pub fn launch_settings() -> bool {
    // The copy that is running, not another one the user happened to open.
    let running = find(TRAY_CLASS).and_then(program_path);
    let Some(path) = running.or_else(|| std::env::current_exe().ok()) else {
        return false;
    };
    if unsafe { IsUserAnAdmin() } == 0 {
        return Command::new(path).arg(crate::SETTINGS_FLAG).spawn().is_ok();
    }
    let program = wide(&path.to_string_lossy());
    let mut command = wide(&format!("\"{}\" {}", path.display(), crate::SETTINGS_FLAG));
    unsafe {
        // Explorer runs with the user's normal token; borrow a copy of it.
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let shell = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if shell.is_null() {
            return false;
        }
        let (mut token, mut copy) = (null_mut(), null_mut());
        let mut started = false;
        if OpenProcessToken(shell, TOKEN_DUPLICATE, &mut token) != 0 {
            let access = TOKEN_QUERY
                | TOKEN_ASSIGN_PRIMARY
                | TOKEN_DUPLICATE
                | TOKEN_ADJUST_DEFAULT
                | TOKEN_ADJUST_SESSIONID;
            if DuplicateTokenEx(
                token,
                access,
                null(),
                SecurityImpersonation,
                TokenPrimary,
                &mut copy,
            ) != 0
            {
                let mut startup: STARTUPINFOW = std::mem::zeroed();
                startup.cb = size_of::<STARTUPINFOW>() as u32;
                let mut process: PROCESS_INFORMATION = std::mem::zeroed();
                started = CreateProcessWithTokenW(
                    copy,
                    0,
                    program.as_ptr(),
                    command.as_mut_ptr(),
                    0,
                    null(),
                    null(),
                    &startup,
                    &mut process,
                ) != 0;
                if started {
                    CloseHandle(process.hProcess);
                    CloseHandle(process.hThread);
                }
                CloseHandle(copy);
            }
            CloseHandle(token);
        }
        CloseHandle(shell);
        started
    }
}
