//! Sends the engine's edits to the focused application.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
    VK_BACK,
};

/// Marks our own input so that the hook lets it through ("GVET").
pub const MAGIC: usize = 0x4756_4554;

const BACKSPACE_SCAN: u16 = 0x0E;
/// Typing any character replaces an inline autocomplete suggestion, which
/// would otherwise swallow the first backspace. It is deleted right after.
const PLACEHOLDER: u16 = 0x202F;

/// Returns false if Windows refused the input.
pub fn send_edit(backspaces: usize, text: &str, clear_suggestion: bool) -> bool {
    let mut inputs = Vec::with_capacity(2 * (backspaces + text.len() + 2));
    let mut backspaces = backspaces;
    if clear_suggestion && backspaces > 0 {
        push_key(&mut inputs, 0, PLACEHOLDER, KEYEVENTF_UNICODE);
        backspaces += 1;
    }
    for _ in 0..backspaces {
        push_key(&mut inputs, VK_BACK, BACKSPACE_SCAN, 0);
    }
    for unit in text.encode_utf16() {
        push_key(&mut inputs, 0, unit, KEYEVENTF_UNICODE);
    }
    let count = inputs.len() as u32;
    unsafe { SendInput(count, inputs.as_ptr(), size_of::<INPUT>() as i32) == count }
}

fn push_key(inputs: &mut Vec<INPUT>, vk: u16, scan: u16, flags: u32) {
    for flags in [flags, flags | KEYEVENTF_KEYUP] {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: MAGIC,
                },
            },
        });
    }
}
