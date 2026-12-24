//! Global keyboard hook, running on its own high-priority thread.
//!
//! Windows silently drops a hook that answers too slowly, so the callback does
//! no I/O and the hook is reinstalled on a timer. Keystrokes are never stored
//! beyond the word being typed.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::thread;

use go_viet_engine::{Edit, Engine, Options};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx, VK_BACK, VK_CAPITAL, VK_CONTROL,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
    VK_SHIFT,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow,
    GetMessageW, GetWindowThreadProcessId, HC_ACTION, HHOOK, HWND_MESSAGE, KBDLLHOOKSTRUCT, MSG,
    PostMessageW, RegisterClassW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_INPUT, WM_KEYDOWN, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW,
};

use crate::hotkey::Hotkey;
use crate::win::wide;
use crate::{output, process, state};

const REINSTALL_INTERVAL_MS: u32 = 10_000;
/// Button press/release bits of `RAWMOUSE.usButtonFlags`, without the wheel.
const MOUSE_BUTTONS: u16 = 0x03FF;

/// Programs that complete text inline while the user types.
const INLINE_AUTOCOMPLETE: &[&str] = &[
    "brave.exe",
    "browser.exe", // Cốc Cốc
    "chrome.exe",
    "excel.exe",
    "firefox.exe",
    "msedge.exe",
    "opera.exe",
    "vivaldi.exe",
];

struct Context {
    hook: HHOOK,
    engine: Engine,
    /// `state::version()` the engine was last configured with.
    version: Option<u32>,
    hotkey: Hotkey,
    window: HWND,
    clear_suggestion: bool,
    /// Tray window to notify when the language is switched.
    notify: (HWND, u32),
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// Starts the hook thread. `message` is posted to `window` on every switch.
pub fn start(window: HWND, message: u32) {
    let window = window as usize;
    thread::spawn(move || unsafe { run((window as HWND, message)) });
}

unsafe fn run(notify: (HWND, u32)) {
    CONTEXT.set(Some(Context {
        hook: null_mut(),
        engine: Engine::new(Options::default()),
        version: None,
        hotkey: Hotkey::default(),
        window: null_mut(),
        clear_suggestion: false,
        notify,
    }));
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let window = create_message_window();
        watch_mouse_buttons(window);
        install_hook();
        SetTimer(window, 1, REINSTALL_INTERVAL_MS, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

/// Installs a fresh hook, then drops the previous one. No key can slip in
/// between because this thread is not pumping messages meanwhile.
unsafe fn install_hook() {
    unsafe {
        let hook = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_proc),
            GetModuleHandleW(null()),
            0,
        );
        if hook.is_null() {
            return; // Keep the old one; the timer tries again.
        }
        let old = with_context(|context| std::mem::replace(&mut context.hook, hook));
        if let Some(old) = old.filter(|old| !old.is_null()) {
            UnhookWindowsHookEx(old);
        }
    }
}

unsafe fn create_message_window() -> HWND {
    let name = wide("GoViet.Hook");
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            class.hInstance,
            null(),
        )
    }
}

/// A click may move the caret, which ends the word. Raw input tells us without
/// slowing down the mouse the way a mouse hook would.
unsafe fn watch_mouse_buttons(window: HWND) {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: window,
    };
    unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => install_hook(),
            WM_INPUT if is_mouse_button(lparam as HRAWINPUT) => {
                with_context(|context| {
                    context.engine.reset();
                    context.hotkey.disarm();
                });
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

unsafe fn is_mouse_button(handle: HRAWINPUT) -> bool {
    unsafe {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let read = GetRawInputData(
            handle,
            RID_INPUT,
            (&raw mut raw).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        read != u32::MAX
            && raw.header.dwType == RIM_TYPEMOUSE
            && raw.data.mouse.Anonymous.Anonymous.usButtonFlags & MOUSE_BUTTONS != 0
    }
}

fn with_context<T>(action: impl FnOnce(&mut Context) -> T) -> Option<T> {
    CONTEXT.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(action))
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let key = &*(lparam as *const KBDLLHOOKSTRUCT);
            // Our own SendInput re-enters this function; let it through.
            if key.dwExtraInfo != output::MAGIC {
                let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                // The context must be released before sending input.
                let edit = with_context(|context| {
                    let edit = context.on_key(key.vkCode as u16, key.scanCode, down);
                    (edit, context.clear_suggestion)
                });
                let (edit, clear_suggestion) = edit.unwrap_or((Edit::PassThrough, false));
                let (backspaces, text, swallow) = match edit {
                    Edit::PassThrough => return CallNextHookEx(null_mut(), code, wparam, lparam),
                    Edit::Replace { backspaces, text } => (backspaces, text, true),
                    Edit::ReplaceThenPass { backspaces, text } => (backspaces, text, false),
                };
                if output::send_edit(backspaces, &text, clear_suggestion) {
                    if swallow {
                        return 1;
                    }
                } else {
                    with_context(|context| context.engine.reset());
                }
            }
        }
        CallNextHookEx(null_mut(), code, wparam, lparam)
    }
}

fn held(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

impl Context {
    fn on_key(&mut self, vk: u16, scan: u32, down: bool) -> Edit {
        let alt_or_win = || held(VK_MENU) || held(VK_LWIN) || held(VK_RWIN);
        // Key states read here do not include the current event yet.
        let other_modifier = match vk {
            VK_LCONTROL | VK_RCONTROL | VK_CONTROL => Some(VK_SHIFT),
            VK_LSHIFT | VK_RSHIFT | VK_SHIFT => Some(VK_CONTROL),
            _ => None,
        };
        if let Some(other) = other_modifier {
            if down {
                self.hotkey
                    .modifier_down(held(vk), held(other), alt_or_win());
            } else if self.hotkey.modifier_up() {
                self.engine.reset();
                state::toggle_enabled();
                unsafe { PostMessageW(self.notify.0, self.notify.1, 0, 0) };
            }
            return Edit::PassThrough;
        }
        if !down {
            return Edit::PassThrough;
        }
        self.hotkey.disarm();
        if vk == VK_CAPITAL {
            return Edit::PassThrough;
        }

        self.track_foreground_window();
        self.apply_settings();

        let shortcut = matches!(vk, VK_LMENU | VK_RMENU | VK_MENU | VK_LWIN | VK_RWIN)
            || held(VK_CONTROL)
            || alt_or_win();
        if !state::enabled() || shortcut {
            self.engine.reset();
            return Edit::PassThrough;
        }
        match vk {
            VK_BACK => self.engine.backspace(),
            0x41..=0x5A => {
                let caps = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0;
                let letter = vk as u8 as char;
                self.engine.type_char(if caps != held(VK_SHIFT) {
                    letter
                } else {
                    letter.to_ascii_lowercase()
                })
            }
            _ => match self.typed_char(vk, scan) {
                Some(c) if !state::shortcuts_paused_in(self.window) => self.engine.type_char(c),
                _ => {
                    self.engine.reset();
                    Edit::PassThrough
                }
            },
        }
    }

    fn apply_settings(&mut self) {
        let version = state::version();
        if self.version != Some(version) {
            self.version = Some(version);
            let settings = state::settings();
            self.engine.set_options(settings.options());
            self.engine.set_shortcuts(settings.engine_shortcuts());
        }
    }

    /// The character a non-letter key types in the focused window's layout.
    fn typed_char(&self, vk: u16, scan: u32) -> Option<char> {
        const KEEP_KEYBOARD_STATE: u32 = 1 << 2;
        let mut keys = [0u8; 256];
        if held(VK_SHIFT) {
            keys[VK_SHIFT as usize] = 0x80;
        }
        let mut text = [0u16; 8];
        let count = unsafe {
            let thread = GetWindowThreadProcessId(self.window, null_mut());
            ToUnicodeEx(
                vk.into(),
                scan,
                keys.as_ptr(),
                text.as_mut_ptr(),
                text.len() as i32,
                KEEP_KEYBOARD_STATE,
                GetKeyboardLayout(thread),
            )
        };
        let c = char::from_u32(text[0].into()).filter(|_| count == 1)?;
        (!c.is_control() || matches!(c, '\r' | '\t')).then_some(c)
    }

    fn track_foreground_window(&mut self) {
        let window = unsafe { GetForegroundWindow() };
        if window != self.window {
            self.window = window;
            self.engine.reset();
            self.clear_suggestion = process::window_program(window)
                .is_some_and(|name| INLINE_AUTOCOMPLETE.contains(&name.as_str()));
        }
    }
}
