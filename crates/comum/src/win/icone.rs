//! HICON → ID2D1Bitmap conversion (shell icons in the Dock, Finder, menus).
//!
//! `GetIconInfo` gives the colour bitmap; `GetDIBits` (32bpp, top-down)
//! reads it as BGRA; `CreateBitmap` uploads it premultiplied. Small cache
//! keyed by the HICON handle — icons are long-lived in a shell session.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1BitmapRenderTarget, ID2D1RenderTarget, D2D1_BITMAP_PROPERTIES};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC, RGBQUAD,
};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON};
use windows::core::PCWSTR;

// SHGetFileInfoW via direct FFI: the windows 0.58 binding for it is gated
// behind the (heavy) Win32_Storage_FileSystem feature, which we avoid.
#[link(name = "shell32")]
extern "system" {
    #[link_name = "SHGetFileInfoW"]
    fn SHGetFileInfoW(pszpath: *const u16, dwfileattributes: u32, psfi: *mut SHFILEINFOW, cbfileinfo: u32, uflags: u32) -> usize;
}

thread_local! {
    static CACHE: RefCell<HashMap<usize, ()>> = RefCell::new(HashMap::new());
}

/// Convert an HICON owned by us into a D2D bitmap on [rt].
/// Caller keeps ownership of the HICON (we do not destroy it).
pub fn icone_para_bitmap(rt: &ID2D1RenderTarget, hicon: HICON) -> Option<ID2D1Bitmap> {
    if hicon.0.is_null() {
        return None;
    }
    unsafe {
        let mut info = ICONINFO::default();
        if GetIconInfo(hicon, &mut info).is_err() {
            return None;
        }
        let bmp: HBITMAP = info.hbmColor;
        if bmp.0.is_null() {
            if !info.hbmMask.0.is_null() { let _ = DeleteObject(info.hbmMask); }
            return None;
        }
        let mut bm = BITMAP::default();
        let n = GetObjectW(bmp, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut core::ffi::c_void));
        if n == 0 {
            let _ = DeleteObject(bmp);
            if !info.hbmMask.0.is_null() { let _ = DeleteObject(info.hbmMask); }
            return None;
        }
        let (w, h) = (bm.bmWidth.max(1) as u32, bm.bmHeight.max(1) as u32);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default()],
        };
        let screen = windows::Win32::Graphics::Gdi::GetDC(None);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let got = GetDIBits(screen, bmp, 0, h, Some(pixels.as_mut_ptr() as *mut core::ffi::c_void), &mut bi, DIB_RGB_COLORS);
        let _ = windows::Win32::Graphics::Gdi::ReleaseDC(None, screen);
        let _ = DeleteObject(bmp);
        if !info.hbmMask.0.is_null() { let _ = DeleteObject(info.hbmMask); }
        if got == 0 {
            return None;
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as *const core::ffi::c_void), w * 4, &props).ok()
    }
}

/// The shell icon (large or small) for a file path or an exe path.
pub fn icone_do_arquivo(caminho: &str, grande: bool) -> Option<HICON> {
    let wide: Vec<u16> = caminho.encode_utf16().chain([0]).collect();
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_ICON | if grande { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    let r = unsafe { SHGetFileInfoW(wide.as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, flags.0) };
    if r == 0 || info.hIcon.0.is_null() {
        None
    } else {
        Some(info.hIcon)
    }
}

pub fn destruir_icone(h: HICON) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(h);
    }
    CACHE.with(|c| {
        c.borrow_mut().remove(&(h.0 as usize));
    });
}

/// Bitmap for a path, cached by path+size scheme in the icon cache of the
/// caller (Finder/Dock keep their own HashMap<HICON, bitmap> per rt; this
/// is the simple one-shot used by small apps).
pub fn bitmap_do_arquivo(rt: &ID2D1RenderTarget, caminho: &str, grande: bool) -> Option<ID2D1Bitmap> {
    let h = icone_do_arquivo(caminho, grande)?;
    let b = icone_para_bitmap(rt, h);
    destruir_icone(h);
    b
}

pub fn _mod() -> Option<HMODULE> {
    None
}
pub fn _hdc(_: HDC) {}
pub fn _rt(_: &ID2D1BitmapRenderTarget) {}
