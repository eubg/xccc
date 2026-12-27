//! DWM integration — the genuine Windows 11 compositor backdrop behind
//! every glass surface.
//!
//! `DWMWA_SYSTEMBACKDROP_TYPE` (attribute 38) asks the Desktop Window
//! Manager to blur/saturate/tint everything behind the window on the GPU:
//!   2 = DWMSBT_MAINWINDOW    (Mica, for main app windows / Explorer)
//!   3 = DWMSBT_TRANSIENTWINDOW (Mica Alt, flyouts)
//!   4 = DWMSBT_TABBEDWINDOW  (Acrylic, for translucent popups/menus)
//! This is real glass, not a painted gradient: the blur is the system's own,
//! it follows wallpaper and window content behind us, and it is what makes
//! the surface read as frosted glass in docs/VIDRO.md ("Fosco" tier).
//!
//! Plus: immersive dark mode (20) so native caption/DWM chrome matches the
//! theme, and window corner preference (33): do-not-round / round /
//! round-small, following the theme's radius.

use windows::core::PCWSTR;
use windows::Win32::Foundation::BOOL;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows::Win32::Graphics::Gdi::{CreatePolygonRgn, SetWindowRgn, HRGN};
use windows::Win32::Foundation::POINT;

use crate::vidro::{pontos_squircle, Retangulo};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backdrop {
    Nenhum,
    Mica,
    MicaAlt,
    Acrilico,
}
impl Backdrop {
    fn valor(self) -> u32 {
        match self {
            Backdrop::Nenhum => 1, // DWMSBT_NONE
            Backdrop::Mica => 2,   // DWMSBT_MAINWINDOW
            Backdrop::MicaAlt => 3,
            Backdrop::Acrilico => 4, // DWMSBT_TABBEDWINDOW (public name for acrylic)
        }
    }
}

fn atributo(hwnd: HWND, id: u32, valor: *const core::ffi::c_void, tam: u32) {
    if hwnd.0.is_null() {
        return;
    }
    // DWMWINDOWATTRIBUTE is a repr-transparent u32 wrapper in windows 0.58.
    let attr = unsafe { std::mem::transmute::<u32, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE>(id) };
    let _ = unsafe { DwmSetWindowAttribute(hwnd, attr, valor, tam) };
}

pub fn aplicar_backdrop(hwnd: HWND, tipo: Backdrop, escuro: bool, cantos_arredondados: bool) {
    let v = tipo.valor();
    atributo(hwnd, 38, &v as *const u32 as *const _, std::mem::size_of::<u32>() as u32); // SYSTEMBACKDROP_TYPE
    let d: BOOL = BOOL::from(escuro);
    atributo(hwnd, 20, &d as *const BOOL as *const _, std::mem::size_of::<BOOL>() as u32); // USE_IMMERSIVE_DARK_MODE
    let c: u32 = if cantos_arredondados { 2 } else { 1 }; // ROUND / DO_NOT_ROUND
    atributo(hwnd, 33, &c as *const u32 as *const _, std::mem::size_of::<u32>() as u32); // WINDOW_CORNER_PREFERENCE
}

/// Clip the window to a squircle rounded rect (client coordinates).
/// This is what gives popup panels their continuous corners even where DWM
/// corner preference does not apply (borderless windows).
pub fn recortar_squircle(hwnd: HWND, r: Retangulo, raio: f32) {
    if hwnd.0.is_null() {
        return;
    }
    let pontos = pontos_squircle(r, raio, 6);
    let pts: Vec<POINT> = pontos.iter().map(|&(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 }).collect();
    let rgn: HRGN = unsafe { CreatePolygonRgn(&pts, windows::Win32::Graphics::Gdi::WINDING) };
    if !rgn.0.is_null() {
        unsafe {
            let _ = SetWindowRgn(hwnd, rgn, BOOL::from(true));
        }
    }
}

/// Remove any region previously applied (system clip takes over again).
pub fn limpar_recorte(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let _ = SetWindowRgn(hwnd, HRGN::default(), BOOL::from(true));
    }
}

/// Tell DWM to use a light/dark caption for *this* window (title-bar DLL).
pub fn modo_escuro_caption(hwnd: HWND, escuro: bool) {
    let d: BOOL = BOOL::from(escuro);
    atributo(hwnd, 20, &d as *const BOOL as *const _, std::mem::size_of::<BOOL>() as u32);
}

pub fn titulo_classe(hwnd: HWND) -> String {
    // small helper kept here so janela/janelas share one implementation
    let mut buf = vec![0u16; 256];
    let n = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut buf)
    };
    buf.truncate(n as usize);
    String::from_utf16_lossy(&buf)
}

pub fn texto_para_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn pcw(s: &[u16]) -> PCWSTR {
    PCWSTR(s.as_ptr())
}
