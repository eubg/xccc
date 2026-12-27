//! WIC image decoding: file -> BGRA pixels -> D2D bitmap.
//! Used by Finder thumbnails / Quick Look, Photos, Preview and Maps tiles.
//! (Signatures verified against windows 0.58 bindings.)

use std::path::Path;

use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    IWICBitmapFrameDecode, IWICBitmapSource, IWICImagingFactory, CLSID_WICImagingFactory,
    GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeMedianCut, WICDecodeOptions,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

fn fabrica_wic() -> Option<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

fn converter_para(factory: &IWICImagingFactory, fonte: &IWICBitmapSource) -> Option<windows::Win32::Graphics::Imaging::IWICFormatConverter> {
    let converter = unsafe { factory.CreateFormatConverter().ok()? };
    let ok = unsafe {
        converter
            .Initialize(
                fonte,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .is_ok()
    };
    if ok { Some(converter) } else { None }
}

fn copiar_bgra(fonte: &IWICBitmapSource) -> Option<(u32, u32, Vec<u8>)> {
    let (mut w, mut h) = (0u32, 0u32);
    unsafe {
        let _ = fonte.GetSize(&mut w, &mut h);
    }
    if w == 0 || h == 0 || w > 20000 || h > 20000 {
        return None;
    }
    let stride = w.saturating_mul(4);
    let mut pixels = vec![0u8; stride.checked_mul(h)? as usize];
    unsafe {
        fonte.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;
    }
    Some((w, h, pixels))
}

/// Decode a file directly to 32bpp BGRA pixels (straight alpha, top-down).
pub fn decodificar_pixels(caminho: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let factory = fabrica_wic()?;
    unsafe {
        let wide: Vec<u16> = caminho.to_string_lossy().encode_utf16().chain([0]).collect();
        let decoder = factory
            .CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeOptions(0))
            .ok()?;
        let frame: IWICBitmapFrameDecode = decoder.GetFrame(0).ok()?;
        let fonte: IWICBitmapSource = frame.cast().ok()?;
        let converter = converter_para(&factory, &fonte)?;
        copiar_bgra(&converter)
    }
}

/// Decode with an optional max dimension (WIC BitmapScaler) — thumbnails.
pub fn decodificar_pixels_limitado(caminho: &Path, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let factory = fabrica_wic()?;
    unsafe {
        let wide: Vec<u16> = caminho.to_string_lossy().encode_utf16().chain([0]).collect();
        let decoder = factory
            .CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeOptions(0))
            .ok()?;
        let frame: IWICBitmapFrameDecode = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        let _ = frame.GetSize(&mut w, &mut h);
        if w == 0 || h == 0 {
            return None;
        }
        let fonte: IWICBitmapSource = if max_dim > 0 && (w > max_dim || h > max_dim) {
            let escala = (max_dim as f32) / (w.max(h) as f32);
            let nw = ((w as f32 * escala) as u32).max(1);
            let nh = ((h as f32 * escala) as u32).max(1);
            let scaler = factory.CreateBitmapScaler().ok()?;
            let base: IWICBitmapSource = frame.cast().ok()?;
            scaler.Initialize(&base, nw, nh, WICBitmapInterpolationModeFant).ok()?;
            scaler.cast().ok()?
        } else {
            frame.cast().ok()?
        };
        let converter = converter_para(&factory, &fonte)?;
        copiar_bgra(&converter)
    }
}

/// Decode bytes (e.g. an HTTP tile) the same way.
pub fn decodificar_bytes(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let factory = fabrica_wic()?;
    unsafe {
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeOptions(0)).ok()?;
        let frame: IWICBitmapFrameDecode = decoder.GetFrame(0).ok()?;
        let fonte: IWICBitmapSource = frame.cast().ok()?;
        let converter = converter_para(&factory, &fonte)?;
        copiar_bgra(&converter)
    }
}

/// Create a D2D bitmap from BGRA pixels (top-down).
pub fn bitmap_de_pixels(rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, w: u32, h: u32, pixels_bgra: &[u8]) -> Option<ID2D1Bitmap> {
    if w == 0 || h == 0 || pixels_bgra.len() < (w * h * 4) as usize {
        return None;
    }
    unsafe {
        let props = windows::Win32::Graphics::Direct2D::D2D1_BITMAP_PROPERTIES {
            pixelFormat: windows::Win32::Graphics::Direct2D::Common::D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        rt.CreateBitmap(
            D2D_SIZE_U { width: w, height: h },
            Some(pixels_bgra.as_ptr() as *const core::ffi::c_void),
            w.saturating_mul(4),
            &props,
        )
        .ok()
    }
}

/// Create a D2D bitmap from a file (full size).
pub fn carregar_bitmap(rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, caminho: &Path) -> Option<ID2D1Bitmap> {
    let (w, h, pixels) = decodificar_pixels(caminho)?;
    bitmap_de_pixels(rt, w, h, &pixels)
}

/// Create a D2D bitmap from decoded bytes.
pub fn bitmap_de_bytes(rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, bytes: &[u8]) -> Option<ID2D1Bitmap> {
    let (w, h, pixels) = decodificar_bytes(bytes)?;
    bitmap_de_pixels(rt, w, h, &pixels)
}

/// Is this file something WIC can probably decode (by extension)?
pub fn eh_imagem(caminho: &Path) -> bool {
    match caminho.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()) {
        Some(e) => matches!(e.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "ico"),
        None => false,
    }
}

pub fn _hstring(_s: &str) -> HSTRING {
    HSTRING::new()
}
