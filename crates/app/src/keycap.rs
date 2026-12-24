//! Drawing for the settings window: everything clickable looks like a key.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

use crate::win::wide;

/// Colours are 0xRRGGBB.
pub const BOARD: u32 = 0xE6ECEA;
pub const INK: u32 = 0x1C2526;
pub const SOFT: u32 = 0x4A5957;
pub const LINE: u32 = 0xCBD6D3;
pub const FIELD_EDGE: u32 = 0x7D8D89;

#[derive(Clone, Copy)]
pub struct Skin {
    pub fill: u32,
    pub edge: u32,
    pub ink: u32,
}

pub const WHITE: Skin = Skin {
    fill: 0xFFFFFF,
    edge: 0xB4C2BE,
    ink: INK,
};
pub const HOVER: Skin = Skin {
    fill: 0xF3F9F7,
    ..WHITE
};
pub const GREEN: Skin = Skin {
    fill: 0x0B6E5F,
    edge: 0x064A40,
    ink: 0xFFFFFF,
};
pub const YELLOW: Skin = Skin {
    fill: 0xFFD23F,
    edge: 0xC79A00,
    ink: INK,
};
pub const FADED: Skin = Skin {
    fill: 0xF3F6F5,
    edge: 0xC5D0CD,
    ink: 0x62706D,
};

pub fn colorref(rgb: u32) -> u32 {
    (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16
}

/// Must run once before any drawing.
pub fn start() {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..unsafe { std::mem::zeroed() }
    };
    let mut token = 0;
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}

pub fn font(size: i32, weight: u32, display: bool) -> HFONT {
    let face = wide(if display {
        "Segoe UI Variable Display"
    } else {
        "Segoe UI Variable Text"
    });
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            OUT_DEFAULT_PRECIS as _,
            CLIP_DEFAULT_PRECIS as _,
            CLEARTYPE_QUALITY as _,
            0,
            face.as_ptr(),
        )
    }
}

pub fn fill(dc: HDC, rect: &RECT, rgb: u32) {
    unsafe {
        let brush = CreateSolidBrush(colorref(rgb));
        FillRect(dc, rect, brush);
        DeleteObject(brush);
    }
}

pub fn rounded(dc: HDC, rect: &RECT, radius: i32, rgb: u32) {
    let (x, y) = (rect.left as f32 - 0.5, rect.top as f32 - 0.5);
    let (w, h) = (
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    );
    let d = (2 * radius) as f32;
    unsafe {
        let (mut graphics, mut path, mut brush) = (null_mut(), null_mut(), null_mut());
        GdipCreateFromHDC(dc, &mut graphics);
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        GdipCreateSolidFill(0xFF00_0000 | rgb, &mut brush);
        GdipFillPath(graphics, brush.cast(), path);
        GdipDeleteBrush(brush.cast());
        GdipDeletePath(path);
        GdipDeleteGraphics(graphics);
    }
}

/// Draws a key and returns the area of its top face. `depth` is how far it
/// stands out; a pushed key sits lower by the same amount.
pub fn key(dc: HDC, rect: &RECT, skin: Skin, radius: i32, depth: i32, pushed: bool) -> RECT {
    let line = 1.max(radius / 7);
    let mut body = *rect;
    if pushed {
        body.top += depth - line;
    }
    rounded(dc, &body, radius, skin.edge);
    let face = RECT {
        left: body.left + line,
        top: body.top + line,
        right: body.right - line,
        bottom: body.bottom - if pushed { line } else { depth },
    };
    rounded(dc, &face, radius - line, skin.fill);
    face
}

pub fn text(dc: HDC, text: &str, rect: &RECT, font: HFONT, rgb: u32, format: DRAW_TEXT_FORMAT) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut rect = *rect;
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, colorref(rgb));
        DrawTextW(
            dc,
            units.as_ptr(),
            units.len() as i32,
            &mut rect,
            format | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}

/// Paints off screen first, so nothing flickers.
pub fn buffered(target: HDC, area: &RECT, draw: impl FnOnce(HDC)) {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    unsafe {
        let dc = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, w, h);
        let old = SelectObject(dc, bitmap);
        SetViewportOrgEx(dc, -area.left, -area.top, null_mut());
        draw(dc);
        SetViewportOrgEx(dc, 0, 0, null_mut());
        BitBlt(target, area.left, area.top, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}
