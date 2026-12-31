//! Settings window, built from standard Windows controls that are drawn as
//! keyboard keys. It runs in its own process, so file dialogs and the shell
//! extensions they load stay out of the process that sees keystrokes.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

use go_viet_engine::{MAX_TEXT_LEN, Shortcuts};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Globalization::{FoldStringW, MAP_COMPOSITE};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus, VK_DELETE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::messages::*;
use crate::update::{self, Offer};
use crate::win::{from_wide, wide};
use crate::{
    SETTINGS_FLAG, UPDATED_FLAG, admin_task, autostart, dialog, icon, keycap, settings, tray,
};

/// Client size at 96 DPI.
const SIZE: (i32, i32) = (820, 660);
const MIN_SIZE: (i32, i32) = (720, 680);
const MAX_IMPORT_BYTES: u64 = 1 << 20;
const MESSAGE_TIMEOUT_MS: u32 = 10_000;

/// The elevated helper finished. wparam: success, lparam: `Startup` wanted.
const WM_STARTUP_DONE: u32 = WM_APP + 21;
/// lparam: a boxed `UpdateEvent` from the worker thread.
const WM_UPDATE: u32 = WM_APP + 22;

// Enter and Escape arrive as these two standard identifiers.
const SAVE: i32 = IDOK;
const CANCEL: i32 = IDCANCEL;
const TOGGLE: i32 = 100;
const TRY: i32 = 101;
const TELEX: i32 = 110;
const SIMPLE: i32 = 111;
const MODERN: i32 = 120;
const CLASSIC: i32 = 121;
const START_OFF: i32 = 130;
const START_NORMAL: i32 = 131;
const START_ADMIN: i32 = 132;
const KEY: i32 = 140;
const TEXT: i32 = 141;
const LIST: i32 = 142;
const DELETE: i32 = 143;
const IMPORT: i32 = 144;
const EXPORT: i32 = 145;
const STATUS: i32 = 150;
const UNDO: i32 = 151;
const UPDATE: i32 = 160;
const VERSION: i32 = 161;
const TITLE_KEYS: i32 = 200;
const TITLE_TRY: i32 = 201;
const TITLE_METHOD: i32 = 202;
const TITLE_TONES: i32 = 203;
const TITLE_START: i32 = 204;
const HINT_START: i32 = 205;
const TITLE_SHORTCUTS: i32 = 206;
const LABEL_KEY: i32 = 207;
const LABEL_TEXT: i32 = 208;

/// Telex key, what it does to "a", and the combining mark it stands for.
const TONES: [(&str, &str, Option<char>); 6] = [
    ("s", "á", Some('\u{301}')),
    ("f", "à", Some('\u{300}')),
    ("r", "ả", Some('\u{309}')),
    ("x", "ã", Some('\u{303}')),
    ("j", "ạ", Some('\u{323}')),
    ("z", "a", None),
];

const CHECK_CAPTION: &str = "Kiểm tra bản mới";

const EMPTY_LIST: &str = "Chưa có gõ tắt nào.\nThử thêm vn thành Việt Nam, rồi gõ vn và dấu cách.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Startup {
    Off,
    Normal,
    Admin,
}

#[derive(Clone, Copy)]
struct Fonts {
    text: HFONT,
    small: HFONT,
    bold: HFONT,
    title: HFONT,
    large: HFONT,
    tone: HFONT,
}

enum UpdateEvent {
    Checked(Result<Option<Offer>, update::Error>),
    Installed(Result<(), update::Error>),
}

/// Never hold a borrow while sending messages: they come back in here.
struct App {
    dpi: i32,
    fonts: Fonts,
    board: HBRUSH,
    white: HBRUSH,
    /// `None` when the tray program is not running.
    vietnamese: Option<bool>,
    lit_tone: Option<usize>,
    shortcuts: Vec<(String, String)>,
    editing: Option<String>,
    deleted: Option<(String, String)>,
    /// Files are being replaced: the window must stay open.
    installing: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn app<T>(action: impl FnOnce(&mut App) -> T) -> T {
    APP.with_borrow_mut(|app| action(app.as_mut().expect("set before the window exists")))
}

fn px(value: i32) -> i32 {
    value * app(|a| a.dpi) / 96
}

fn load_fonts(dpi: i32) -> Fonts {
    let font = |size, weight, display| keycap::font(size * dpi / 96, weight, display);
    Fonts {
        text: font(14, FW_NORMAL, false),
        small: font(13, FW_NORMAL, false),
        bold: font(14, FW_SEMIBOLD, false),
        title: font(16, FW_SEMIBOLD, true),
        large: font(18, FW_NORMAL, false),
        tone: font(38, FW_SEMIBOLD, true),
    }
}

pub fn run(updated: bool) {
    if updated {
        // The window of the old version is closing.
        for _ in 0..50 {
            if find(SETTINGS_CLASS).is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    if let Some(window) = find(SETTINGS_CLASS) {
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        return;
    }
    keycap::start();
    admin_task::refresh();
    unsafe {
        let dpi = GetDpiForSystem() as i32;
        APP.set(Some(App {
            dpi,
            fonts: load_fonts(dpi),
            board: CreateSolidBrush(keycap::colorref(keycap::BOARD)),
            white: CreateSolidBrush(0x00FF_FFFF),
            vietnamese: None,
            lit_tone: None,
            shortcuts: Vec::new(),
            editing: None,
            deleted: None,
            installing: false,
        }));
        let window = create_window(dpi as u32);
        if window.is_null() {
            return;
        }
        create_controls(window);
        apply_fonts(window);
        layout(window);
        refresh(window, "");
        if updated {
            update::clean_up();
            say(window, &format!("Đã cập nhật lên bản {}.", update::VERSION));
        }
        ShowWindow(window, SW_SHOWNORMAL);
        SetForegroundWindow(window);
        SetFocus(item(window, TRY));

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && key_pressed(window, msg.wParam as u16) {
                continue;
            }
            if IsDialogMessageW(window, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Enter presses the focused button; Delete removes the selected shortcut.
fn key_pressed(window: HWND, vk: u16) -> bool {
    let focus = unsafe { GetFocus() };
    let id = unsafe { GetDlgCtrlID(focus) };
    match vk {
        VK_RETURN if matches!(id, TOGGLE | DELETE | IMPORT | EXPORT | UNDO | UPDATE) => {
            unsafe { SendMessageW(focus, BM_CLICK, 0, 0) };
            true
        }
        VK_DELETE if id == LIST => {
            delete_selected(window);
            true
        }
        _ => false,
    }
}

fn window_size((width, height): (i32, i32), dpi: u32) -> (i32, i32) {
    let scale = |v: i32| v * dpi as i32 / 96;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scale(width),
        bottom: scale(height),
    };
    unsafe { AdjustWindowRectExForDpi(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0, dpi) };
    (rect.right - rect.left, rect.bottom - rect.top)
}

unsafe fn create_window(dpi: u32) -> HWND {
    let class_name = wide(SETTINGS_CLASS);
    unsafe {
        let (width, height) = window_size(SIZE, dpi);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class_name.as_ptr(),
            hIcon: icon::create(true, 32 * dpi as i32 / 96),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        let mut screen: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut screen).cast(), 0);
        let height = height.min(screen.bottom - screen.top);
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class_name.as_ptr(),
            wide("Gõ Việt").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            screen.left + (screen.right - screen.left - width) / 2,
            screen.top + (screen.bottom - screen.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        // The title bar continues the board. Windows 10 ignores this.
        let color = keycap::colorref(keycap::BOARD);
        DwmSetWindowAttribute(
            window,
            DWMWA_CAPTION_COLOR as u32,
            (&raw const color).cast(),
            size_of::<u32>() as u32,
        );
        window
    }
}

fn create_controls(window: HWND) {
    let create = |class: &str, id: i32, text: &str, style: u32| unsafe {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            window,
            id as usize as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
    };
    let label = |id, text| create("STATIC", id, text, 0);
    let button = |id, text| {
        create(
            "BUTTON",
            id,
            text,
            WS_TABSTOP | WS_GROUP | BS_PUSHBUTTON as u32,
        )
    };
    let field = |id| {
        create(
            "EDIT",
            id,
            "",
            WS_TABSTOP | WS_GROUP | ES_AUTOHSCROLL as u32,
        )
    };
    let radio = |id, text, first: bool| {
        let group = if first { WS_GROUP | WS_TABSTOP } else { 0 };
        create("BUTTON", id, text, BS_AUTORADIOBUTTON as u32 | group);
    };
    // Creation order is Tab order, and a label names the control after it.
    label(TITLE_KEYS, "Phím dấu");
    button(TOGGLE, "");
    label(TITLE_TRY, "Gõ thử");
    field(TRY);
    label(TITLE_METHOD, "Kiểu gõ");
    radio(TELEX, "Telex\nw thành ư", true);
    radio(SIMPLE, "Đơn giản\nw vẫn là w", false);
    label(TITLE_TONES, "Đặt dấu");
    radio(MODERN, "hoà, thuý\nkiểu mới", true);
    radio(CLASSIC, "hòa, thúy\nkiểu cũ", false);
    label(TITLE_START, "Mở cùng Windows");
    radio(START_OFF, "Tắt", true);
    radio(START_NORMAL, "Thường", false);
    radio(START_ADMIN, "Admin", false);
    label(
        HINT_START,
        "Admin gõ được cả trong ứng dụng chạy quyền Administrator. Windows chỉ hỏi một lần khi bật.",
    );
    label(VERSION, concat!("Phiên bản ", env!("APP_VERSION")));
    button(UPDATE, CHECK_CAPTION);
    label(TITLE_SHORTCUTS, "Gõ tắt");
    label(LABEL_KEY, "Gõ");
    field(KEY);
    label(LABEL_TEXT, "Thành");
    field(TEXT);
    create(
        "BUTTON",
        SAVE,
        "Thêm",
        WS_TABSTOP | WS_GROUP | BS_DEFPUSHBUTTON as u32,
    );
    let list = LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT;
    create(
        "LISTBOX",
        LIST,
        "",
        WS_TABSTOP | WS_GROUP | WS_VSCROLL | list as u32,
    );
    button(DELETE, "Xoá");
    button(IMPORT, "Nhập từ tệp");
    button(EXPORT, "Xuất ra tệp");
    label(STATUS, "");
    button(UNDO, "Hoàn tác");
    unsafe {
        SendMessageW(item(window, KEY), EM_SETLIMITTEXT, 31, 0);
        SendMessageW(item(window, TEXT), EM_SETLIMITTEXT, MAX_TEXT_LEN, 0);
        SendMessageW(item(window, TRY), EM_SETLIMITTEXT, 300, 0);
        ShowWindow(item(window, UNDO), SW_HIDE);
    }
}

fn item(window: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(window, id) }
}

fn apply_fonts(window: HWND) {
    let fonts = app(|a| a.fonts);
    for (font, ids) in [
        (
            fonts.title,
            &[
                TITLE_KEYS,
                TITLE_METHOD,
                TITLE_TONES,
                TITLE_START,
                TITLE_SHORTCUTS,
            ][..],
        ),
        (fonts.bold, &[TITLE_TRY]),
        (fonts.large, &[TRY]),
        (fonts.small, &[VERSION, HINT_START, LABEL_KEY, LABEL_TEXT]),
        (fonts.text, &[KEY, TEXT, STATUS, LIST]),
    ] {
        for &id in ids {
            unsafe { SendMessageW(item(window, id), WM_SETFONT, font as usize, 1) };
        }
    }
}

fn client(window: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { GetClientRect(window, &mut rect) };
    rect
}

fn area(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

/// Frames drawn around the borderless edit controls, in pixels.
fn field_frame(window: HWND, id: i32) -> RECT {
    let width = client(window).right;
    let (_, right) = columns(width);
    match id {
        TRY => area(px(92), px(158), width - px(92) - px(28), px(42)),
        KEY => area(right, px(271), px(92), px(38)),
        _ => {
            let left = right + px(100);
            area(left, px(271), width - px(28) - px(94) - left, px(38))
        }
    }
}

/// Width of the left column and start of the right one, in pixels.
fn columns(width: i32) -> (i32, i32) {
    let left = (width - px(56 + 32)) * 465 / 1000;
    (left, px(28 + 32) + left)
}

fn tone_key(window: HWND, index: usize) -> RECT {
    let (gap, start) = (px(10), px(28));
    let width = (client(window).right - 2 * start - 5 * gap) / 6;
    area(start + index as i32 * (width + gap), px(60), width, px(84))
}

fn layout(window: HWND) {
    let RECT {
        right: width,
        bottom: height,
        ..
    } = client(window);
    let place = |id, r: RECT| unsafe {
        MoveWindow(
            item(window, id),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            1,
        );
    };
    let edge = px(28);
    let (left_width, right) = columns(width);
    let right_width = width - edge - right;

    place(TITLE_KEYS, area(edge, px(22), px(200), px(24)));
    place(
        TOGGLE,
        area(width - edge - px(190), px(12), px(190), px(38)),
    );
    place(TITLE_TRY, area(edge, px(169), px(60), px(22)));

    let row = |ids: &[i32], top: i32, height: i32| {
        let count = ids.len() as i32;
        let key = (left_width - (count - 1) * px(8)) / count;
        for (i, &id) in ids.iter().enumerate() {
            place(
                id,
                area(edge + i as i32 * (key + px(8)), px(top), key, px(height)),
            );
        }
    };
    place(TITLE_METHOD, area(edge, px(222), left_width, px(24)));
    row(&[TELEX, SIMPLE], 249, 56);
    place(TITLE_TONES, area(edge, px(322), left_width, px(24)));
    row(&[MODERN, CLASSIC], 349, 56);
    place(TITLE_START, area(edge, px(422), left_width, px(24)));
    row(&[START_OFF, START_NORMAL, START_ADMIN], 449, 40);
    place(HINT_START, area(edge, px(496), left_width, px(38)));

    place(TITLE_SHORTCUTS, area(right, px(222), right_width, px(24)));
    place(LABEL_KEY, area(right, px(250), px(90), px(20)));
    place(LABEL_TEXT, area(right + px(100), px(250), px(120), px(20)));
    place(SAVE, area(width - edge - px(86), px(270), px(86), px(41)));
    let buttons = height - px(92);
    place(
        LIST,
        area(right, px(322), right_width, buttons - px(10) - px(322)),
    );
    place(UPDATE, area(edge, buttons, px(150), px(40)));
    place(
        VERSION,
        area(
            edge + px(164),
            buttons + px(10),
            left_width - px(164),
            px(20),
        ),
    );
    place(IMPORT, area(right, buttons, px(116), px(40)));
    place(EXPORT, area(right + px(124), buttons, px(112), px(40)));
    place(DELETE, area(width - edge - px(70), buttons, px(70), px(40)));
    place(
        STATUS,
        area(edge, height - px(34), width - 2 * edge - px(110), px(22)),
    );
    place(
        UNDO,
        area(width - edge - px(100), height - px(44), px(100), px(36)),
    );

    for (id, line) in [(TRY, 26), (KEY, 20), (TEXT, 20)] {
        let r = field_frame(window, id);
        let top = r.top + (r.bottom - r.top - px(line)) / 2;
        place(
            id,
            area(r.left + px(11), top, r.right - r.left - px(22), px(line)),
        );
    }
    unsafe {
        SendMessageW(item(window, LIST), LB_SETITEMHEIGHT, 0, px(42) as isize);
        InvalidateRect(window, null(), 0);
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
            WM_COMMAND => command(window, (wparam & 0xFFFF) as i32, (wparam >> 16) as u32),
            WM_NOTIFY => {
                let header = &*(lparam as *const NMHDR);
                if header.code == NM_CUSTOMDRAW {
                    return draw_button(&*(lparam as *const NMCUSTOMDRAW));
                }
            }
            WM_DRAWITEM => {
                draw_shortcut(&*(lparam as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_PAINT => paint(window),
            WM_ERASEBKGND => return 1,
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
                let id = GetDlgCtrlID(lparam as HWND);
                let ink = if matches!(id, HINT_START | VERSION) {
                    keycap::SOFT
                } else {
                    keycap::INK
                };
                SetTextColor(wparam as HDC, keycap::colorref(ink));
                SetBkColor(wparam as HDC, keycap::colorref(keycap::BOARD));
                return app(|a| a.board) as LRESULT;
            }
            WM_CTLCOLOREDIT => {
                SetTextColor(wparam as HDC, keycap::colorref(keycap::INK));
                SetBkColor(wparam as HDC, 0x00FF_FFFF);
                return app(|a| a.white) as LRESULT;
            }
            WM_REFRESH => refresh(window, ""),
            WM_STARTUP_DONE => finish_startup(window, wparam != 0, lparam),
            WM_UPDATE => update_event(window, *Box::from_raw(lparam as *mut UpdateEvent)),
            WM_CLOSE if app(|a| a.installing) => {
                say(window, "Đang cập nhật, chờ một chút rồi hãy đóng.");
            }
            WM_TIMER => say(window, ""),
            WM_SIZE if wparam as u32 != SIZE_MINIMIZED => layout(window),
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam as *mut MINMAXINFO);
                let (width, height) = window_size(MIN_SIZE, GetDpiForWindow(window).max(96));
                (info.ptMinTrackSize.x, info.ptMinTrackSize.y) = (width, height);
            }
            WM_DPICHANGED => {
                let dpi = (wparam & 0xFFFF) as i32;
                app(|a| {
                    a.dpi = dpi;
                    a.fonts = load_fonts(dpi);
                });
                apply_fonts(window);
                let r = &*(lparam as *const RECT);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                SetWindowPos(window, null_mut(), r.left, r.top, w, h, flags);
            }
            WM_DESTROY => {
                post(TRAY_CLASS, WM_PAUSE_SHORTCUTS, 0, 0);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

fn paint(window: HWND) {
    let (fonts, lit, vietnamese, empty) =
        app(|a| (a.fonts, a.lit_tone, a.vietnamese, a.shortcuts.is_empty()));
    let focus = unsafe { GetDlgCtrlID(GetFocus()) };
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let target = BeginPaint(window, &mut paint);
        let whole = client(window);
        keycap::buffered(target, &whole, |dc| {
            keycap::fill(dc, &whole, keycap::BOARD);
            for (i, (name, sample, _)) in TONES.iter().enumerate() {
                let pushed = lit == Some(i);
                let skin = match vietnamese {
                    Some(true) if pushed => keycap::YELLOW,
                    Some(true) => keycap::WHITE,
                    _ => keycap::FADED,
                };
                let rect = tone_key(window, i);
                let mut face = keycap::key(dc, &rect, skin, px(9), px(6), pushed);
                face.left += px(12);
                face.right -= px(14);
                face.top += px(6);
                keycap::text(dc, name, &face, fonts.title, skin.ink, DT_LEFT);
                let format = DT_RIGHT | DT_BOTTOM | DT_SINGLELINE;
                keycap::text(dc, sample, &face, fonts.tone, skin.ink, format);
            }
            if empty {
                let (_, left) = columns(whole.right);
                let rect = area(left, px(332), whole.right - px(28) - left, px(60));
                keycap::text(
                    dc,
                    EMPTY_LIST,
                    &rect,
                    fonts.text,
                    keycap::SOFT,
                    DT_WORDBREAK,
                );
            }
            for id in [TRY, KEY, TEXT] {
                let mut rect = field_frame(window, id);
                let (edge, line) = if focus == id {
                    (keycap::INK, px(2).max(2))
                } else {
                    (keycap::FIELD_EDGE, 1)
                };
                keycap::rounded(dc, &rect, px(6), edge);
                InflateRect(&mut rect, -line, -line);
                keycap::rounded(dc, &rect, px(5), 0xFF_FFFF);
            }
        });
        EndPaint(window, &paint);
    }
}

fn text_of(control: HWND) -> String {
    let mut text = [0u16; 1024];
    unsafe { GetWindowTextW(control, text.as_mut_ptr(), text.len() as i32) };
    from_wide(&text)
}

fn set_text(control: HWND, text: &str) {
    if text_of(control) != text {
        unsafe { SetWindowTextW(control, wide(text).as_ptr()) };
    }
}

fn draw_button(info: &NMCUSTOMDRAW) -> LRESULT {
    if info.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let button = info.hdr.hwndFrom;
    let id = info.hdr.idFrom as i32;
    let fonts = app(|a| a.fonts);
    let state = |flag| info.uItemState & flag != 0;
    let checked = unsafe { SendMessageW(button, BM_GETCHECK, 0, 0) } == BST_CHECKED as isize;
    let on = checked || id == TOGGLE && app(|a| a.vietnamese) == Some(true);
    let disabled = unsafe { IsWindowEnabled(button) } == 0;
    let skin = match () {
        _ if on => keycap::GREEN,
        _ if disabled => keycap::FADED,
        _ if state(CDIS_HOT) => keycap::HOVER,
        _ => keycap::WHITE,
    };
    let caption = text_of(button);
    let whole = client(button);
    keycap::buffered(info.hdc, &whole, |dc| {
        keycap::fill(dc, &whole, keycap::BOARD);
        let pushed = checked || state(CDIS_SELECTED);
        let mut face = keycap::key(dc, &whole, skin, px(7), px(4), pushed);
        if state(CDIS_FOCUS) {
            // A ring in the text colour shows on every skin.
            let mut ring = face;
            let step = px(2).max(2);
            unsafe { InflateRect(&mut ring, -step, -step) };
            keycap::rounded(dc, &ring, px(5), skin.ink);
            unsafe { InflateRect(&mut ring, -step, -step) };
            keycap::rounded(dc, &ring, px(4), skin.fill);
        }
        if let Some((title, detail)) = caption.split_once('\n') {
            face.left += px(14);
            face.top += px(6);
            keycap::text(dc, title, &face, fonts.text, skin.ink, DT_LEFT);
            face.top += px(20);
            keycap::text(dc, detail, &face, fonts.small, skin.ink, DT_LEFT);
        } else {
            let font = if id == TOGGLE { fonts.bold } else { fonts.text };
            let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            keycap::text(dc, &caption, &face, font, skin.ink, format);
        }
    });
    CDRF_SKIPDEFAULT as LRESULT
}

fn draw_shortcut(info: &DRAWITEMSTRUCT) {
    let fonts = app(|a| a.fonts);
    let row = info.rcItem;
    let entry = app(|a| a.shortcuts.get(info.itemID as usize).cloned());
    keycap::buffered(info.hDC, &row, |dc| {
        let selected = info.itemState & ODS_SELECTED != 0;
        keycap::fill(dc, &row, if selected { 0xD3E0DC } else { keycap::BOARD });
        let Some((key, text)) = entry else {
            if info.itemState & ODS_FOCUS != 0 {
                keycap::fill(dc, &row, 0xD3E0DC);
            }
            return;
        };
        keycap::fill(
            dc,
            &RECT {
                top: row.bottom - 1,
                ..row
            },
            keycap::LINE,
        );
        let mut size = RECT::default();
        let units: Vec<u16> = key.encode_utf16().collect();
        unsafe {
            let old = SelectObject(dc, fonts.bold);
            DrawTextW(
                dc,
                units.as_ptr(),
                units.len() as i32,
                &mut size,
                DT_CALCRECT | DT_NOPREFIX,
            );
            SelectObject(dc, old);
        }
        let width = (size.right + px(20))
            .max(px(48))
            .min((row.right - row.left) / 2);
        let cap = area(row.left + px(4), row.top + px(7), width, px(28));
        let face = keycap::key(dc, &cap, keycap::WHITE, px(5), px(3), false);
        let line = DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
        keycap::text(dc, &key, &face, fonts.bold, keycap::INK, line | DT_CENTER);
        let rest = RECT {
            left: cap.right + px(12),
            right: row.right - px(6),
            ..row
        };
        keycap::text(dc, &text, &rest, fonts.text, keycap::INK, line);
        if info.itemState & ODS_FOCUS != 0 && info.itemState & ODS_NOFOCUSRECT == 0 {
            unsafe { DrawFocusRect(dc, &row) };
        }
    });
}

fn command(window: HWND, id: i32, code: u32) {
    match (id, code) {
        (TRY | KEY | TEXT, EN_SETFOCUS | EN_KILLFOCUS) => {
            unsafe { InvalidateRect(window, &field_frame(window, id), 0) };
            if id != TRY {
                // Typing "vn" here must not turn into "Việt Nam".
                let on = code == EN_SETFOCUS;
                post(TRAY_CLASS, WM_PAUSE_SHORTCUTS, on.into(), window as isize);
            }
        }
        (TRY, EN_CHANGE) => light_tone(window),
        (LIST, LBN_SELCHANGE) => edit_selected(window),
        (LIST, LBN_DBLCLK) => {
            unsafe { SetFocus(item(window, TEXT)) };
        }
        (_, BN_CLICKED) => clicked(window, id),
        _ => {}
    }
}

fn clicked(window: HWND, id: i32) {
    match id {
        TOGGLE => post(TRAY_CLASS, WM_TOGGLE, 0, 0),
        TELEX | SIMPLE => change(window, "", |s| s.simple_telex = id == SIMPLE),
        MODERN | CLASSIC => change(window, "", |s| s.classic_tones = id == CLASSIC),
        START_OFF => set_startup(window, Startup::Off),
        START_NORMAL => set_startup(window, Startup::Normal),
        START_ADMIN => set_startup(window, Startup::Admin),
        // Enter in the practice field is not a request to save.
        SAVE if unsafe { GetFocus() } != item(window, TRY) => save_shortcut(window),
        CANCEL => edit(window, None),
        DELETE => delete_selected(window),
        UNDO => undo(window),
        UPDATE => check_for_update(window),
        IMPORT => {
            if let Some(path) = dialog::open(window) {
                import(window, path);
            }
        }
        EXPORT => {
            if let Some(path) = dialog::save(window) {
                say(
                    window,
                    match fs::write(path, settings::load().export()) {
                        Ok(()) => "Đã xuất danh sách.",
                        Err(_) => "Chưa ghi được tệp. Hãy chọn thư mục khác.",
                    },
                );
            }
        }
        _ => {}
    }
}

/// Pushes down the key of the tone that was typed last.
fn light_tone(window: HWND) {
    let text = text_of(item(window, TRY));
    let word = text.split_whitespace().last().unwrap_or_default();
    let lit = word.chars().rev().find_map(tone_of);
    if app(|a| std::mem::replace(&mut a.lit_tone, lit)) != lit {
        unsafe {
            for i in 0..TONES.len() {
                InvalidateRect(window, &tone_key(window, i), 0);
            }
        }
    }
}

fn tone_of(c: char) -> Option<usize> {
    let decomposed = decompose(c);
    TONES
        .iter()
        .position(|(_, _, mark)| mark.is_some_and(|mark| decomposed.contains(&mark)))
}

/// Canonical decomposition, done by Windows.
fn decompose(c: char) -> Vec<char> {
    let mut source = [0u16; 2];
    let source = c.encode_utf16(&mut source);
    let mut target = [0u16; 16];
    let count = unsafe {
        FoldStringW(
            MAP_COMPOSITE,
            source.as_ptr(),
            source.len() as i32,
            target.as_mut_ptr(),
            target.len() as i32,
        )
    };
    char::decode_utf16(target[..count.max(0) as usize].iter().copied())
        .flatten()
        .collect()
}

fn say(window: HWND, message: &str) {
    set_text(item(window, STATUS), message);
    unsafe {
        KillTimer(window, 1);
        if message.is_empty() {
            app(|a| a.deleted = None);
        } else {
            SetTimer(window, 1, MESSAGE_TIMEOUT_MS, None);
        }
        let undo = app(|a| a.deleted.is_some());
        ShowWindow(item(window, UNDO), if undo { SW_SHOWNA } else { SW_HIDE });
    }
}

fn selected(window: HWND) -> Option<(String, String)> {
    let index = unsafe { SendMessageW(item(window, LIST), LB_GETCURSEL, 0, 0) };
    app(|a| a.shortcuts.get(usize::try_from(index).ok()?).cloned())
}

fn edit_selected(window: HWND) {
    let entry = selected(window);
    edit(window, entry);
}

/// Loads an entry into the form, or clears it to add a new one.
fn edit(window: HWND, entry: Option<(String, String)>) {
    let editing = entry.as_ref().map(|(key, _)| key.clone());
    let (key, text) = entry.unwrap_or_default();
    set_text(item(window, KEY), &key);
    set_text(item(window, TEXT), &text);
    set_text(
        item(window, SAVE),
        if editing.is_some() { "Lưu" } else { "Thêm" },
    );
    unsafe {
        EnableWindow(item(window, DELETE), editing.is_some().into());
        if editing.is_none() {
            SendMessageW(item(window, LIST), LB_SETCURSEL, usize::MAX, 0);
        }
    }
    app(|a| a.editing = editing);
}

fn save_shortcut(window: HWND) {
    let complain = |id, message| {
        say(window, message);
        unsafe { SetFocus(item(window, id)) };
    };
    let Some(key) = Shortcuts::normalize_key(&text_of(item(window, KEY))) else {
        return complain(KEY, "Phím tắt chỉ gồm chữ cái viết liền, ví dụ vn.");
    };
    let Some(text) = Shortcuts::normalize_text(&text_of(item(window, TEXT))) else {
        return complain(TEXT, "Nhập nội dung sẽ hiện ra, trên một dòng.");
    };
    let editing = app(|a| a.editing.clone());
    let exists = app(|a| a.shortcuts.iter().any(|(k, _)| *k == key));
    if exists && editing.as_ref() != Some(&key) {
        app(|a| a.editing = Some(key.clone()));
        set_text(item(window, SAVE), "Lưu");
        return complain(TEXT, &format!("{key} đã có. Bấm Lưu để thay nội dung cũ."));
    }
    app(|a| a.deleted = None);
    edit(window, None);
    change(window, &format!("Đã lưu {key}."), |s| {
        if let Some(old) = editing {
            s.shortcuts.remove(&old);
        }
        s.add_shortcut(&key, &text);
    });
    unsafe { SetFocus(item(window, KEY)) };
}

fn delete_selected(window: HWND) {
    let Some(entry) = selected(window) else {
        return;
    };
    let key = entry.0.clone();
    unsafe { SetFocus(item(window, LIST)) };
    edit(window, None);
    app(|a| a.deleted = Some(entry));
    change(window, &format!("Đã xoá {key}."), |s| {
        s.shortcuts.remove(&key);
    });
}

fn undo(window: HWND) {
    if let Some((key, text)) = app(|a| a.deleted.take()) {
        unsafe { SetFocus(item(window, LIST)) };
        change(window, &format!("Đã khôi phục {key}."), |s| {
            s.add_shortcut(&key, &text);
        });
    }
}

fn import(window: HWND, path: PathBuf) {
    let content = fs::metadata(&path)
        .ok()
        .filter(|info| info.len() <= MAX_IMPORT_BYTES)
        .and_then(|_| fs::read_to_string(&path).ok());
    let Some(content) = content else {
        return say(
            window,
            "Chưa đọc được tệp. Hãy chọn tệp văn bản UTF-8 nhỏ hơn 1 MB.",
        );
    };
    let mut settings = settings::load();
    let (added, skipped) = settings.import(&content);
    let mut message = format!("Đã nhập {added} gõ tắt.");
    if skipped > 0 {
        message.push_str(&format!(" Bỏ qua {skipped} dòng không hợp lệ."));
    }
    edit(window, None);
    change(window, &message, |s| *s = settings);
}

fn change(window: HWND, message: &str, action: impl FnOnce(&mut settings::Settings)) {
    let mut settings = settings::load();
    action(&mut settings);
    let saved = settings::save(&settings).is_ok();
    post(TRAY_CLASS, WM_RELOAD, 0, 0);
    refresh(
        window,
        if saved {
            message
        } else {
            "Chưa lưu được cài đặt. Hãy kiểm tra ổ đĩa còn trống rồi thử lại."
        },
    );
}

fn current_startup() -> Startup {
    if admin_task::is_enabled() {
        Startup::Admin
    } else if autostart::is_enabled() {
        Startup::Normal
    } else {
        Startup::Off
    }
}

fn enable_startup(window: HWND, enabled: bool) {
    for id in [START_OFF, START_NORMAL, START_ADMIN] {
        unsafe { EnableWindow(item(window, id), enabled.into()) };
    }
}

fn set_startup(window: HWND, wanted: Startup) {
    let current = current_startup();
    if wanted == current {
        if wanted != Startup::Normal {
            // Another copy of the program may have left an entry.
            autostart::set_enabled(false);
        }
        return;
    }
    if wanted != Startup::Admin && current != Startup::Admin {
        let ok = autostart::set_enabled(wanted == Startup::Normal);
        let message = "Windows không cho đổi mục khởi động. Hãy thử lại.";
        return refresh(window, if ok { "" } else { message });
    }
    say(window, "Bấm Yes khi Windows hỏi quyền.");
    enable_startup(window, false);
    // Waits for the UAC prompt, so keep it off the window's thread.
    let target = window as usize;
    thread::spawn(move || {
        let window = target as HWND;
        let ok = admin_task::set_enabled(window, wanted == Startup::Admin);
        unsafe { PostMessageW(window, WM_STARTUP_DONE, ok.into(), wanted as isize) };
    });
}

fn finish_startup(window: HWND, ok: bool, wanted: isize) {
    enable_startup(window, true);
    if !ok {
        let message = "Chưa đổi được. Hãy chọn lại và bấm Yes khi Windows hỏi quyền.";
        return refresh(window, message);
    }
    let normal = wanted == Startup::Normal as isize;
    autostart::set_enabled(normal);
    if wanted == Startup::Admin as isize {
        // The installed copy is waiting for the old one to exit.
        post(TRAY_CLASS, WM_HAND_OVER, 0, 0);
    } else {
        post(TRAY_CLASS, WM_RELOAD, 1, 0);
    }
    refresh(window, "Đã đổi cách khởi động.");
}

/// Shows the current state everywhere. An empty message keeps the last one.
fn refresh(window: HWND, message: &str) {
    let settings = settings::load();
    let vietnamese = tray::ask_vietnamese();
    let startup = current_startup();
    app(|a| a.vietnamese = vietnamese);

    let toggle = item(window, TOGGLE);
    set_text(
        toggle,
        match vietnamese {
            Some(true) => "Đang gõ tiếng Việt",
            Some(false) => "Đang gõ tiếng Anh",
            None => "Bộ gõ chưa chạy",
        },
    );
    unsafe { EnableWindow(toggle, vietnamese.is_some().into()) };
    for (id, on) in [
        (TELEX, !settings.simple_telex),
        (SIMPLE, settings.simple_telex),
        (MODERN, !settings.classic_tones),
        (CLASSIC, settings.classic_tones),
        (START_OFF, startup == Startup::Off),
        (START_NORMAL, startup == Startup::Normal),
        (START_ADMIN, startup == Startup::Admin),
    ] {
        unsafe { SendMessageW(item(window, id), BM_SETCHECK, on.into(), 0) };
    }

    let shortcuts: Vec<_> = settings.shortcuts.into_iter().collect();
    if app(|a| a.shortcuts != shortcuts) || shortcuts.is_empty() {
        fill_list(window, shortcuts);
    }
    unsafe { InvalidateRect(window, null(), 0) };
    if !message.is_empty() {
        say(window, message);
    }
}

fn fill_list(window: HWND, shortcuts: Vec<(String, String)>) {
    let list = item(window, LIST);
    let rows: Vec<String> = shortcuts.iter().map(|(k, t)| format!("{k}: {t}")).collect();
    app(|a| a.shortcuts = shortcuts);
    unsafe {
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for row in &rows {
            SendMessageW(list, LB_ADDSTRING, 0, wide(row).as_ptr() as isize);
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
        ShowWindow(list, if rows.is_empty() { SW_HIDE } else { SW_SHOWNA });
        EnableWindow(item(window, EXPORT), i32::from(!rows.is_empty()));
    }
    if app(|a| a.editing.is_none()) {
        edit(window, None);
    }
}

/// Runs slow work on another thread and brings the result back as a message.
fn in_background(window: HWND, work: impl FnOnce(HWND) -> UpdateEvent + Send + 'static) {
    let target = window as usize;
    thread::spawn(move || {
        let window = target as HWND;
        let event = Box::into_raw(Box::new(work(window)));
        unsafe {
            if PostMessageW(window, WM_UPDATE, 0, event as isize) == 0 {
                drop(Box::from_raw(event));
            }
        }
    });
}

/// The caption shows progress; the button works again when there is none.
fn show_progress(window: HWND, progress: Option<&str>) {
    let button = item(window, UPDATE);
    set_text(button, progress.unwrap_or(CHECK_CAPTION));
    unsafe {
        EnableWindow(button, progress.is_none().into());
        InvalidateRect(button, null(), 0);
    }
}

fn check_for_update(window: HWND) {
    say(window, "");
    show_progress(window, Some("Đang kiểm tra…"));
    in_background(window, |_| UpdateEvent::Checked(update::check()));
}

fn update_event(window: HWND, event: UpdateEvent) {
    match event {
        UpdateEvent::Checked(Ok(Some(offer))) if wants(window, &offer) => {
            app(|a| a.installing = true);
            show_progress(window, Some("Đang cập nhật…"));
            in_background(window, move |window| {
                UpdateEvent::Installed(update::install(window, &offer))
            });
            return;
        }
        UpdateEvent::Checked(Ok(Some(_))) => {}
        UpdateEvent::Checked(Ok(None)) => say(window, "Bạn đang dùng bản mới nhất."),
        UpdateEvent::Installed(Ok(())) => {
            app(|a| a.installing = false);
            // This file is the new version by now.
            if let Ok(program) = std::env::current_exe() {
                let _ = Command::new(program)
                    .args([SETTINGS_FLAG, UPDATED_FLAG])
                    .spawn();
            }
            unsafe { DestroyWindow(window) };
            return;
        }
        UpdateEvent::Checked(Err(error)) | UpdateEvent::Installed(Err(error)) => {
            app(|a| a.installing = false);
            say(window, explain(&error));
        }
    }
    show_progress(window, None);
    refresh(window, "");
}

fn wants(window: HWND, offer: &Offer) -> bool {
    let text = format!(
        "Có bản {} (bạn đang dùng {}).\n\n{}\n\nCập nhật ngay? Gõ tắt và cài đặt được giữ nguyên.",
        offer.version(),
        update::VERSION,
        offer.notes(),
    );
    let answer = unsafe {
        MessageBoxW(
            window,
            wide(&text).as_ptr(),
            wide("Gõ Việt").as_ptr(),
            MB_YESNO | MB_ICONINFORMATION,
        )
    };
    answer == IDYES
}

fn explain(error: &update::Error) -> &'static str {
    match error {
        update::Error::SwitchedOff => "Bản này không có chức năng cập nhật.",
        update::Error::Offline => "Chưa kết nối được. Hãy kiểm tra mạng rồi thử lại.",
        update::Error::NothingPublished => "Chưa có bản nào được phát hành.",
        update::Error::Untrusted => {
            "Bản tải về không đúng chữ ký nên đã bỏ, app chưa thay đổi. Hãy thử lại sau."
        }
        update::Error::DoesNotRun => "Bản mới không chạy được trên máy này nên đã giữ lại bản cũ.",
        update::Error::NotInstalled => {
            "Chưa thay được file. Nếu Windows hỏi quyền, hãy bấm Yes rồi thử lại."
        }
    }
}
