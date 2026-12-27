//! DirectWrite text: one shared factory, Segoe UI (the Windows system UI
//! font — closest freely-available match to the macOS look on Windows 11).

use std::cell::RefCell;

use windows::core::{PCWSTR, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;

thread_local! {
    static FABRICA: RefCell<Option<IDWriteFactory>> = const { RefCell::new(None) };
}

pub fn fabrica() -> Option<IDWriteFactory> {
    FABRICA.with(|f| {
        let mut f = f.borrow_mut();
        if f.is_none() {
            *f = unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) }.ok();
        }
        f.clone()
    })
}

pub fn formato(tamanho: f32, negrito: bool) -> Option<IDWriteTextFormat> {
    let fab = fabrica()?;
    let fonte: Vec<u16> = "Segoe UI".encode_utf16().chain([0]).collect();
    let locale: Vec<u16> = "en-US".encode_utf16().chain([0]).collect();
    unsafe {
        fab.CreateTextFormat(
            PCWSTR(fonte.as_ptr()),
            None,
            if negrito { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            tamanho,
            PCWSTR(locale.as_ptr()),
        )
        .ok()
    }
}

pub fn medir(formato: &IDWriteTextFormat, texto: &str, largura_max: f32) -> Result<(f32, f32)> {
    let fab = fabrica().ok_or_else(|| windows::core::Error::from_hresult(windows::core::HRESULT(-2147467259)))?;
    let u: Vec<u16> = texto.encode_utf16().collect();
    let layout = unsafe { fab.CreateTextLayout(&u, formato, largura_max, 10000.0)? };
    let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    unsafe { layout.GetMetrics(&mut m)? };
    Ok((m.width, m.height))
}

pub fn _tamanho_caixa(hwnd: HWND) -> D2D_SIZE_F {
    let _ = hwnd;
    D2D_SIZE_F { width: 0.0, height: 0.0 }
}
