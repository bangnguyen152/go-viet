//! "Start with Windows", through the current user's Run key.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};

use crate::STARTUP_FLAG;
use crate::win::{from_wide, wide};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "GoViet";

/// The quotes keep paths with spaces from being split into arguments.
fn quoted_program() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", path.to_str()?))
}

fn command(program: &str) -> String {
    format!("{program} {STARTUP_FLAG}")
}

/// True only if the entry starts this very executable.
pub fn is_enabled() -> bool {
    is_enabled_in(RUN_KEY)
}

fn is_enabled_in(key: &str) -> bool {
    match (read(key), quoted_program()) {
        // Version 0.1.0 wrote the entry without the flag.
        (Some(entry), Some(program)) => entry == command(&program) || entry == program,
        _ => false,
    }
}

/// Disabling removes the entry even if another copy of the program wrote it:
/// two entries would start the program twice.
pub fn set_enabled(enabled: bool) -> bool {
    set_enabled_in(RUN_KEY, enabled)
}

fn set_enabled_in(key: &str, enabled: bool) -> bool {
    let (key, value) = (wide(key), wide(VALUE));
    unsafe {
        if !enabled {
            let status = RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr());
            return matches!(status, ERROR_SUCCESS | ERROR_FILE_NOT_FOUND);
        }
        let Some(program) = quoted_program() else {
            return false;
        };
        let data = wide(&command(&program));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            size_of_val(data.as_slice()) as u32,
        ) == ERROR_SUCCESS
    }
}

/// Repairs what version 0.1.0 could leave behind: an entry next to the
/// administrator task, or one without the flag.
pub fn tidy(admin_task: bool) {
    tidy_in(RUN_KEY, admin_task);
}

fn tidy_in(key: &str, admin_task: bool) {
    if admin_task {
        set_enabled_in(key, false);
    } else if is_enabled_in(key) {
        set_enabled_in(key, true);
    }
}

fn read(key: &str) -> Option<String> {
    let mut data = [0u16; 1024];
    let mut size = size_of_val(&data) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(VALUE).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then(|| from_wide(&data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Registry::RegDeleteTreeW;

    fn write(key: &str, text: &str) {
        let data = wide(text);
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(VALUE).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                size_of_val(data.as_slice()) as u32,
            )
        };
        assert_eq!(status, ERROR_SUCCESS);
    }

    #[test]
    fn entries_of_this_and_other_copies() {
        // Never the real Run key.
        let key = &format!("Software\\GoVietTest{}", std::process::id());
        let program = quoted_program().unwrap();
        let other = "\"C:\\Users\\A\\Desktop\\GoViet\\go-viet.exe\"";

        assert!(set_enabled_in(key, true));
        assert_eq!(read(key), Some(format!("{program} --startup")));
        assert!(is_enabled_in(key));

        // An entry from 0.1.0 still counts, and gets the flag.
        write(key, &program);
        assert!(is_enabled_in(key));
        tidy_in(key, false);
        assert_eq!(read(key), Some(format!("{program} --startup")));

        // Another copy's entry: left alone, unless the task starts us already.
        write(key, other);
        assert!(!is_enabled_in(key));
        tidy_in(key, false);
        assert_eq!(read(key).as_deref(), Some(other));
        tidy_in(key, true);
        assert_eq!(read(key), None);

        write(key, other);
        assert!(set_enabled_in(key, false));
        assert_eq!(read(key), None);
        assert!(set_enabled_in(key, false), "nothing left to delete");
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
    }
}
