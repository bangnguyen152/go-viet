//! Draws the tray icon at the exact size the taskbar needs.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FW_BOLD, GdiFlush,
    OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

const RED: [f32; 3] = [200.0, 45.0, 40.0];
const GREY: [f32; 3] = [96.0, 100.0, 108.0];

/// "V" on red while Vietnamese is on, "E" on grey otherwise.
pub fn create(vietnamese: bool, size: i32) -> HICON {
    let (letter, color) = if vietnamese { ('V', RED) } else { ('E', GREY) };
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut bits = null_mut();
        let dc = CreateCompatibleDC(null_mut());
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return null_mut();
        }
        let face = crate::win::wide("Segoe UI");
        let font = CreateFontW(
            -size * 13 / 16,
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            OUT_DEFAULT_PRECIS as _,
            CLIP_DEFAULT_PRECIS as _,
            ANTIALIASED_QUALITY as _,
            0,
            face.as_ptr(),
        );
        let old_bitmap = SelectObject(dc, bitmap);
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0x00FF_FFFF);
        let mut rect = RECT {
            left: 0,
            top: -size / 8, // Capitals sit low in the line box.
            right: size,
            bottom: size,
        };
        DrawTextW(
            dc,
            &(letter as u16),
            1,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
        );
        GdiFlush();

        // White on black text doubles as a coverage mask for the letter.
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size * size) as usize);
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let text = (*pixel >> 8 & 0xFF) as f32 / 255.0;
            let alpha = rounded_square(i as i32 % size, i as i32 / size, size);
            let [r, g, b] = color.map(|c| ((c + (255.0 - c) * text) * alpha) as u32);
            *pixel = ((alpha * 255.0) as u32) << 24 | r << 16 | g << 8 | b;
        }

        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: bitmap,
        });
        DeleteObject(mask);
        DeleteObject(bitmap);
        DeleteObject(font);
        DeleteDC(dc);
        icon
    }
}

/// Anti-aliased coverage of a pixel by a rounded square filling the icon.
fn rounded_square(x: i32, y: i32, size: i32) -> f32 {
    let half = size as f32 / 2.0;
    let radius = size as f32 * 0.22;
    let edge = |v: i32| ((v as f32 + 0.5 - half).abs() - (half - radius)).max(0.0);
    (radius + 0.5 - edge(x).hypot(edge(y))).clamp(0.0, 1.0)
}
