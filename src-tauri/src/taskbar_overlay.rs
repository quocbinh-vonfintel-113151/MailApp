//! Windows-only taskbar icon badging via ITaskbarList3::SetOverlayIcon.
//!
//! Tauri's `Window::set_icon` updates the title bar and preview thumbnail
//! but Windows caches the pinned taskbar icon separately and refuses to
//! repaint it just from WM_SETICON. SetOverlayIcon is the official API
//! for badges -- it composites a small 16x16 icon onto the bottom-right
//! corner of the existing taskbar icon.

#![cfg(target_os = "windows")]

use anyhow::{anyhow, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO};

/// Apply an overlay icon to the taskbar button for `hwnd`. `png_bytes = None`
/// clears any existing overlay.
pub fn set_overlay(hwnd: HWND, png_bytes: Option<&[u8]>) -> Result<()> {
    unsafe {
        // CoInitializeEx is idempotent on a given thread; ignore "already
        // initialised" returns.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| anyhow!("CoCreateInstance(TaskbarList): {e}"))?;
        taskbar
            .HrInit()
            .map_err(|e| anyhow!("ITaskbarList3::HrInit: {e}"))?;

        let hicon = match png_bytes {
            Some(bytes) => hicon_from_png(bytes)?,
            None => HICON::default(),
        };

        let description = PCWSTR::null();
        taskbar
            .SetOverlayIcon(hwnd, hicon, description)
            .map_err(|e| anyhow!("SetOverlayIcon: {e}"))?;

        if !hicon.is_invalid() {
            let _ = DestroyIcon(hicon);
        }
    }
    Ok(())
}

/// Decode PNG bytes and build a Win32 HICON from the resulting RGBA pixels.
fn hicon_from_png(bytes: &[u8]) -> Result<HICON> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| anyhow!("decode overlay PNG: {e}"))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let mut pixels = img.into_raw();

    // Windows' 32-bit DIBs are BGRA, not RGBA. Swap B and R per pixel.
    for chunk in pixels.chunks_exact_mut(4) {
        chunk.swap(0, 2);
    }

    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
                ..Default::default()
            },
            bmiColors: [Default::default()],
        };

        let hdc = GetDC(None);
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let hbm_color = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| anyhow!("CreateDIBSection: {e}"))?;
        ReleaseDC(None, hdc);

        core::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());

        // All-zero AND mask -- color bitmap carries its own alpha channel.
        // CreateBitmap expects a stride that's a multiple of 2 bytes.
        let stride = ((w + 15) / 16) * 2;
        let mask_bits = vec![0u8; (stride * h) as usize];
        let hbm_mask = CreateBitmap(
            w as i32,
            h as i32,
            1,
            1,
            Some(mask_bits.as_ptr() as *const _),
        );

        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };

        let hicon = CreateIconIndirect(&icon_info).map_err(|e| anyhow!("CreateIconIndirect: {e}"))?;

        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        let _ = DeleteObject(HGDIOBJ(hbm_mask.0));

        Ok(hicon)
    }
}
