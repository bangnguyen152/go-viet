//! Standard Windows "Open" and "Save as" dialogs for shortcut lists.

use std::path::PathBuf;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OPENFILENAMEW,
};

use crate::win::{copy_wide, from_wide, wide};

pub fn open(owner: HWND) -> Option<PathBuf> {
    show(owner, false)
}

pub fn save(owner: HWND) -> Option<PathBuf> {
    show(owner, true)
}

fn show(owner: HWND, save: bool) -> Option<PathBuf> {
    let filter = wide("Danh sách gõ tắt (*.txt)\0*.txt\0Mọi tệp\0*.*\0");
    let extension = wide("txt");
    let mut path = [0u16; 4096];
    if save {
        copy_wide(&mut path, "go-tat.txt");
    }
    unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = owner;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = path.as_mut_ptr();
        dialog.nMaxFile = path.len() as u32;
        dialog.lpstrDefExt = extension.as_ptr();
        dialog.Flags = OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let accepted = if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        };
        (accepted != 0).then(|| PathBuf::from(from_wide(&path)))
    }
}
