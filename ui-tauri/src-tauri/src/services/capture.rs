#![cfg(windows)]

use std::ffi::c_void;
use std::mem::size_of;

use base64::Engine;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    GetWindowDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    HGDIOBJ, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS, PW_CLIENTONLY};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, IsIconic, PW_RENDERFULLCONTENT,
};

use crate::services::clients;

const MAX_CAPTURE_SIDE: i32 = 8192;

struct Dib {
    dc: windows::Win32::Graphics::Gdi::HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    old: HGDIOBJ,
    bits: *mut c_void,
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

fn create_dib(width: i32, height: i32) -> Option<Dib> {
    if width <= 0 || height <= 0 || width > MAX_CAPTURE_SIDE || height > MAX_CAPTURE_SIDE {
        return None;
    }
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative height gives a top-down buffer, matching the pixel
                // order we hand to the PNG encoder.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) => bitmap,
            Err(_) => {
                let _ = DeleteDC(dc);
                return None;
            }
        };
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        Some(Dib { dc, bitmap, old, bits })
    }
}

fn encode_png(bgra: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for pixel in bgra.chunks_exact(4) {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }
    Some(out)
}

/// Mirrors ClientManager.CaptureWindow: client area when it is valid,
/// PrintWindow first and BitBlt as the fallback.
pub fn capture_window(window: HWND) -> Option<String> {
    unsafe {
        if window.0.is_null() || IsIconic(window).as_bool() {
            return None;
        }
        let mut window_rect = RECT::default();
        if GetWindowRect(window, &mut window_rect).is_err()
            || window_rect.right <= window_rect.left
            || window_rect.bottom <= window_rect.top
        {
            return None;
        }
        let mut client_rect = RECT::default();
        let use_client = GetClientRect(window, &mut client_rect).is_ok()
            && client_rect.right > 0
            && client_rect.bottom > 0;
        let width = if use_client { client_rect.right } else { window_rect.right - window_rect.left };
        let height = if use_client { client_rect.bottom } else { window_rect.bottom - window_rect.top };
        let dib = create_dib(width, height)?;
        let flags = PRINT_WINDOW_FLAGS(
            if use_client { PW_CLIENTONLY.0 } else { 0 } | PW_RENDERFULLCONTENT,
        );
        let mut captured = PrintWindow(window, dib.dc, flags).as_bool();
        if !captured {
            let window_dc = GetWindowDC(Some(window));
            if !window_dc.is_invalid() {
                let (mut source_x, mut source_y) = (0, 0);
                if use_client {
                    let mut origin = POINT { x: 0, y: 0 };
                    if ClientToScreen(window, &mut origin).as_bool() {
                        source_x = origin.x - window_rect.left;
                        source_y = origin.y - window_rect.top;
                    }
                }
                captured = BitBlt(
                    dib.dc,
                    0,
                    0,
                    width,
                    height,
                    Some(window_dc),
                    source_x,
                    source_y,
                    SRCCOPY,
                )
                .is_ok();
                ReleaseDC(Some(window), window_dc);
            }
        }
        if !captured {
            return None;
        }
        let length = (width as usize) * (height as usize) * 4;
        let pixels = std::slice::from_raw_parts(dib.bits as *const u8, length);
        let png = encode_png(pixels, width as u32, height as u32)?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        ))
    }
}

pub fn capture_client(pid: u32) -> Option<String> {
    let window = clients::game_window_for_pid(pid).or_else(|| clients::main_window_for_pid(pid))?;
    capture_window(window)
}
