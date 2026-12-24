//! Manual end-to-end check. Needs a running go-viet and a desktop session.
//!
//!   type_keys self              type into our own text box and compare
//!   type_keys <program> <keys>  type into the foreground window, but only
//!                               while it belongs to <program> (e.g. msedge)
//!   type_keys <program> <keys> <hwnd>   the same, after activating a window
//!
//! In <keys>, `<` is Backspace. Focus is checked before every key so that
//! nothing is typed into a window the user switched to.

use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CASES: &[(&str, &str)] = &[
    ("diepej", "diệp"),
    ("tieengs vieetj", "tiếng việt"),
    ("Tooi ddang gox tieengs Vieetj", "Tôi đang gõ tiếng Việt"),
    ("HOAF BINHF", "HOÀ BÌNH"),
    ("nguoiwf dduowngf truowngf", "người đường trường"),
    ("ddawcj bieetj<<<<toots", "đặc tốt"),
    ("ass class www.a", "as class ww.a"),
    ("toans<n 123 ddeefu", "toán 123 đều"),
    (
        "khuyur tay ngoanwf ngoeof nghieeng quyeenr sachs",
        "khuỷu tay ngoằn ngoèo nghiêng quyển sách",
    ),
];

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn key(vk: u16, up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn tap(vk: u16) {
    key(vk, false);
    key(vk, true);
}

fn type_keys(keys: &str, delay: Duration, focused: &dyn Fn() -> bool) {
    for c in keys.chars() {
        if !focused() {
            eprintln!("ABORT: focus moved away");
            std::process::exit(2);
        }
        if c == '<' {
            tap(VK_BACK);
        } else {
            let scan = unsafe { VkKeyScanW(c as u16) };
            let shift = scan & 0x100 != 0;
            if shift {
                key(VK_SHIFT, false);
            }
            tap(scan as u16 & 0xFF);
            if shift {
                key(VK_SHIFT, true);
            }
        }
        std::thread::sleep(delay);
    }
}

fn program(window: HWND) -> String {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
    }
    let path = String::from_utf16_lossy(&path[..len as usize]).to_lowercase();
    let name = path.rsplit('\\').next().unwrap_or_default();
    name.trim_end_matches(".exe").to_string()
}

fn pump(duration: Duration) {
    let end = Instant::now() + duration;
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while Instant::now() < end {
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn text_of(window: HWND) -> String {
    let mut text = [0u16; 4096];
    let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..len as usize])
}

fn open_text_box(class: &str) -> HWND {
    unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            wide(class).as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            200,
            200,
            700,
            120,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        SetForegroundWindow(window);
        SetFocus(window);
        pump(Duration::from_millis(400));
        window
    }
}

fn self_check() -> bool {
    unsafe { LoadLibraryW(wide("msftedit.dll").as_ptr()) };
    let mut failures = 0;
    let mut check = |label: &str, actual: String, expected: &str| {
        let ok = actual == expected;
        failures += u32::from(!ok);
        println!(
            "{} {label}: {actual:?}{}",
            if ok { "ok  " } else { "FAIL" },
            if ok {
                String::new()
            } else {
                format!(" expected {expected:?}")
            }
        );
    };
    for class in ["EDIT", "RICHEDIT50W"] {
        let window = open_text_box(class);
        let focused = || unsafe { GetForegroundWindow() == window };
        let clear = || {
            unsafe { SetWindowTextW(window, wide("").as_ptr()) };
            tap(VK_ESCAPE); // Ends the word being tracked.
            pump(Duration::from_millis(30));
        };
        // 0 ms is faster than anyone can type.
        for delay in [0, 15] {
            for (keys, expected) in CASES {
                clear();
                type_keys(keys, Duration::from_millis(delay), &focused);
                pump(Duration::from_millis(150));
                check(
                    &format!("{class} {delay}ms {keys}"),
                    text_of(window),
                    expected,
                );
            }
        }

        clear();
        tap(VK_CAPITAL);
        type_keys("vieetj", Duration::ZERO, &focused);
        tap(VK_CAPITAL);
        pump(Duration::from_millis(150));
        check(&format!("{class} Caps Lock"), text_of(window), "VIỆT");

        for expected in ["vieetj", "việt"] {
            clear();
            key(VK_CONTROL, false);
            key(VK_SHIFT, false);
            key(VK_SHIFT, true);
            key(VK_CONTROL, true);
            type_keys("vieetj", Duration::ZERO, &focused);
            pump(Duration::from_millis(150));
            check(&format!("{class} Ctrl+Shift"), text_of(window), expected);
        }

        // Outlive at least one hook reinstall while typing.
        clear();
        let words = 45;
        for _ in 0..words {
            type_keys("tieengs ", Duration::from_millis(30), &focused);
            pump(Duration::from_millis(5));
        }
        pump(Duration::from_millis(200));
        let expected = "tiếng ".repeat(words);
        let actual = text_of(window);
        let same = actual
            .chars()
            .zip(expected.chars())
            .take_while(|(a, b)| a == b)
            .count();
        println!(
            "     {class} long run: {same} of {} characters match",
            expected.chars().count()
        );
        check(&format!("{class} long run"), actual, &expected);
        unsafe { DestroyWindow(window) };
        pump(Duration::from_millis(100));
    }
    println!("{failures} failure(s)");
    failures == 0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["self"] => std::process::exit(i32::from(!self_check())),
        [name, keys, ref window @ ..] => {
            if let Some(window) = window.first().and_then(|w| w.parse::<usize>().ok()) {
                bring_to_front(window as HWND);
            }
            let focused = || program(unsafe { GetForegroundWindow() }) == name;
            type_keys(keys, Duration::from_millis(20), &focused);
        }
        _ => {
            eprintln!("usage: type_keys self | type_keys <program> <keys>");
            std::process::exit(64);
        }
    }
}

/// Windows only lets the thread that owns the foreground change it, so join
/// that thread's input queue for a moment.
fn bring_to_front(window: HWND) {
    unsafe {
        let own = GetCurrentThreadId();
        for _ in 0..10 {
            let front = GetForegroundWindow();
            if front == window {
                break;
            }
            let other = GetWindowThreadProcessId(front, null_mut());
            AttachThreadInput(own, other, 1);
            BringWindowToTop(window);
            SetForegroundWindow(window);
            AttachThreadInput(own, other, 0);
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    std::thread::sleep(Duration::from_millis(500));
}
