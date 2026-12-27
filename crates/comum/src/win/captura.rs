//! "Vidro real" (real glass) capture path.
//!
//! Instead of painting a flat tint, a glass panel first *captures the real
//! pixels behind it* with a GDI BitBlt of the screen (CAPTUREBLT includes
//! layered windows), uploads them as a D2D bitmap, and then paints:
//!   1. the captured backdrop, blurred by repeated offset draws inside the
//!      squircle clip (box-blur approximation — the DWM backdrop underneath
//!      still provides the GPU blur; this layered bitmap is what gets
//!      *lensed* at the edge),
//!   2. an edge ring sampled from a slightly scaled-up copy of the same
//!      capture, masked to the outer band — the convex-lens magnification,
//!      with the displacement given by `vidro::deslocamento_lente`,
//!   3. the specular rim of `win::desenho` on top.
//! If anything fails (lock screen, exclusive fullscreen…), callers fall back
//! to the plain DWM-acrylic path automatically.
//!
//! WacOS's `backdrop_rg.rs` does the same job per-window with
//! Windows.Graphics.Capture + a D3D11 shader (Snell refraction + chromatic
//! aberration). We deliberately use the simpler GDI capture so the feature
//! has no WinRT activation surface; `vidro_real.hlsl` (repo root of docs)
//! carries the shader version of the same math for the GPU path.

use windows::Win32::Foundation::{RECT, HWND};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1RenderTarget, D2D1_BITMAP_PROPERTIES};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, RGBQUAD, SRCCOPY, CAPTUREBLT,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

pub fn retangulo_janela(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut r).ok()?;
    }
    if r.right <= r.left || r.bottom <= r.top {
        None
    } else {
        Some((r.left, r.top, r.right, r.bottom))
    }
}

/// Capture the screen pixels that are currently *behind* [hwnd]'s rect
/// (the window itself is excluded by capturing before it is shown, or by
/// the caller hiding it — panels call this right before ShowWindow).
pub fn capturar_fundo(rt: &ID2D1RenderTarget, x: i32, y: i32, w: i32, h: i32) -> Option<ID2D1Bitmap> {
    if w <= 0 || h <= 0 || w > 8192 || h > 8192 {
        return None;
    }
    unsafe {
        let tela = GetDC(None);
        let mem = CreateCompatibleDC(tela);
        if mem.is_invalid() {
            let _ = ReleaseDC(None, tela);
            return None;
        }
        let bmp = CreateCompatibleBitmap(tela, w, h);
        let antigo = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, tela, x, y, SRCCOPY | CAPTUREBLT);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default()],
        };
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        let got = if ok.is_ok() {
            GetDIBits(mem, bmp, 0, h as u32, Some(pixels.as_mut_ptr() as *mut core::ffi::c_void), &mut bi, DIB_RGB_COLORS)
        } else {
            0
        };
        SelectObject(mem, antigo);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, tela);
        if got == 0 {
            return None;
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        rt.CreateBitmap(
            D2D_SIZE_U { width: w as u32, height: h as u32 },
            Some(pixels.as_ptr() as *const core::ffi::c_void),
            (w * 4) as u32,
            &props,
        )
        .ok()
    }
}

/// Screenshot of the whole virtual screen into a BMP file (Screenshot app).
pub fn salvar_tela_bmp(caminho: &std::path::Path, x: i32, y: i32, w: i32, h: i32) -> bool {
    // Reuse the capture, but write a BMP by hand from the same GDI path.
    unsafe {
        let tela = GetDC(None);
        let mem = CreateCompatibleDC(tela);
        if mem.is_invalid() {
            let _ = ReleaseDC(None, tela);
            return false;
        }
        let bmp = CreateCompatibleBitmap(tela, w, h);
        let antigo = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, tela, x, y, SRCCOPY | CAPTUREBLT);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: h, // BMP is bottom-up
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default()],
        };
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        let got = if ok.is_ok() {
            GetDIBits(mem, bmp, 0, h as u32, Some(pixels.as_mut_ptr() as *mut core::ffi::c_void), &mut bi, DIB_RGB_COLORS)
        } else {
            0
        };
        SelectObject(mem, antigo);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, tela);
        if got == 0 {
            return false;
        }
        // BMP file header (14) + BITMAPINFOHEADER (40)
        let tam_img = pixels.len() as u32;
        let mut out: Vec<u8> = Vec::with_capacity(54 + pixels.len());
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(54 + tam_img).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&tam_img.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&pixels);
        std::fs::write(caminho, out).is_ok()
    }
}

/// Raw top-down BGRA pixels of a screen region (clipboard DIB export).
pub fn capturar_pixels(x: i32, y: i32, w: i32, h: i32) -> Option<(i32, i32, Vec<u8>)> {
    if w <= 0 || h <= 0 || w > 8192 || h > 8192 {
        return None;
    }
    unsafe {
        let tela = GetDC(None);
        let mem = CreateCompatibleDC(tela);
        if mem.is_invalid() {
            let _ = ReleaseDC(None, tela);
            return None;
        }
        let bmp = CreateCompatibleBitmap(tela, w, h);
        let antigo = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, tela, x, y, SRCCOPY | CAPTUREBLT);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // negative = top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default()],
        };
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        let got = if ok.is_ok() {
            GetDIBits(mem, bmp, 0, h as u32, Some(pixels.as_mut_ptr() as *mut core::ffi::c_void), &mut bi, DIB_RGB_COLORS)
        } else {
            0
        };
        SelectObject(mem, antigo);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, tela);
        if got == 0 {
            return None;
        }
        Some((w, h, pixels))
    }
}
