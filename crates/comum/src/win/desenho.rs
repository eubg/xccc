//! Direct2D glass painting: tint + squircle clip + specular rim.
//!
//! The rim is the WacOS `borda` concept reimplemented: a darkened outer
//! edge (regular glass), two 1px specular strokes whose gradient runs from
//! the lit corner (opposite the pointer, driven by `vidro::MolaLuz`) to
//! everywhere else, and a faint ambient white stroke so the glass never has
//! an edgeless side. "Clear" glass (Tahoe) drops the dark edge and brightens
//! the ambient stroke. Strength is scaled by `vidro_contorno` (0..2).

use std::cell::RefCell;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, ID2D1Bitmap, ID2D1Factory1,
    ID2D1Geometry, ID2D1HwndRenderTarget, ID2D1PathGeometry, ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_LEADING;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_TRAILING;
use windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_NO_WRAP;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use windows::core::Interface;

use crate::tema::Paleta;
use crate::vidro::{pontos_squircle, raio_que_cabe, MolaLuz, Retangulo};

thread_local! {
    static FABRICA: RefCell<Option<ID2D1Factory1>> = const { RefCell::new(None) };
}

pub fn fabrica() -> Option<ID2D1Factory1> {
    FABRICA.with(|f| {
        let mut f = f.borrow_mut();
        if f.is_none() {
            *f = unsafe { D2D1CreateFactory::<ID2D1Factory1>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.ok();
        }
        f.clone()
    })
}

pub fn interp_linear() -> windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE {
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
}

pub fn cor(c: (f32, f32, f32, f32)) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}
pub fn cor_a(c: (f32, f32, f32, f32), alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: alpha }
}

pub fn rect_d2d(r: Retangulo) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.direita(), bottom: r.baixo() }
}

pub fn criar_rt(hwnd: HWND, largura: u32, altura: u32) -> Option<ID2D1HwndRenderTarget> {
    let fab = fabrica()?;
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: windows::Win32::Graphics::Direct2D::Common::D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: Default::default(),
    };
    let hw = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U { width: largura, height: altura },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    unsafe { fab.CreateHwndRenderTarget(&props, &hw).ok() }
}

pub fn caminho_squircle(rt: &ID2D1RenderTarget, r: Retangulo, raio: f32) -> Option<ID2D1PathGeometry> {
    let fab = fabrica()?;
    let geo: ID2D1PathGeometry = unsafe { fab.CreatePathGeometry().ok()?.cast().ok()? };
    let sink = unsafe { geo.Open().ok()? };
    let pts = pontos_squircle(r, raio, 7);
    if let Some((f0, _)) = pts.first() {
        let _ = f0;
    }
    unsafe {
        if let Some(&(x, y)) = pts.first() {
            sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_FILLED);
        }
        for &(x, y) in pts.iter().skip(1) {
            sink.AddLine(D2D_POINT_2F { x, y });
        }
        let _ = sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
    }
    let _ = rt;
    Some(geo)
}

fn pincel(rt: &ID2D1RenderTarget, c: (f32, f32, f32, f32)) -> Option<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(&cor(c), None).ok() }
}
fn pincel_a(rt: &ID2D1RenderTarget, c: (f32, f32, f32, f32), a: f32) -> Option<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(&cor_a(c, a), None).ok() }
}

/// Solid brush for ad-hoc strokes (shell panels).
pub fn pincel_solido(rt: &ID2D1RenderTarget, c: &D2D1_COLOR_F) -> windows::core::Result<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(c, None) }
}

/// A very soft fake contact shadow: expanding strokes outside the rect.
/// Panels should leave a transparent margin around themselves for this.
pub fn desenhar_sombra(rt: &ID2D1RenderTarget, r: Retangulo, raio: f32) {
    for i in (1..=6).rev() {
        let m = i as f32 * 2.0;
        let g = r.encolher(-m);
        if let Some(geo) = caminho_squircle(rt, g, raio + m) {
            if let Some(br) = pincel_a(rt, (0.0, 0.0, 0.0, 1.0), 0.018 * (7 - i) as f32) {
                unsafe {
                    let _ = rt.DrawGeometry(&geo, &br, 2.0, None);
                }
            }
        }
    }
}

/// Optional captured backdrop at [opacidade], drawn inside the rect.
pub fn desenhar_fundo_capturado(rt: &ID2D1RenderTarget, bmp: &ID2D1Bitmap, r: Retangulo, opacidade: f32) {
    unsafe {
        let _ = rt.DrawBitmap(bmp, Some(&rect_d2d(r)), opacidade, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
    }
}

/// The glass piece itself: tint + optional real backdrop + specular rim.
/// [luz] is the pointer light (x/y in window coords, -1 = default corner).
pub fn desenhar_vidro(
    rt: &ID2D1RenderTarget,
    r: Retangulo,
    raio: f32,
    paleta: &Paleta,
    contorno: f32,
    fundo: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
    luz: Option<&MolaLuz>,
    escuro: bool,
) {
    let raio = raio_que_cabe(raio, r.w, r.h);
    letSomeGeo(rt, r, raio, paleta, contorno, fundo, luz, escuro);
}

fn letSomeGeo(
    rt: &ID2D1RenderTarget,
    r: Retangulo,
    raio: f32,
    paleta: &Paleta,
    contorno: f32,
    fundo: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
    luz: Option<&MolaLuz>,
    escuro: bool,
) {
    let Some(geo) = caminho_squircle(rt, r, raio) else { return };
    unsafe {
        // Real-glass backdrop first (captured pixels, lens ring simulated by
        // a scaled copy masked by the rim pass below). Interior gets a tint
        // veil over it so content stays legible.
        if let Some(bmp) = fundo {
            let _ = rt.DrawBitmap(bmp, Some(&rect_d2d(r)), 0.85, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            let magnif = 1.0 + 0.012;
            let grande = Retangulo::novo(
                r.x - r.w * (magnif - 1.0) / 2.0,
                r.y - r.h * (magnif - 1.0) / 2.0,
                r.w * magnif,
                r.h * magnif,
            );
            // clip to squircle so the magnified copy only lenses the edge band
            rt.PushAxisAlignedClip(&rect_d2d(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let _ = rt.DrawBitmap(bmp, Some(&rect_d2d(grande)), 0.35, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            rt.PopAxisAlignedClip();
        }
        if let Some(br) = pincel(rt, paleta.vidro) {
            let _ = rt.FillGeometry(&geo, &br, None::<&windows::Win32::Graphics::Direct2D::ID2D1Brush>);
        }
        // Dark outer edge (regular glass only).
        if !paleta.claro && paleta.borda_escura > 0.001 && contorno > 0.001 {
            let dentro = r.encolher(0.5);
            if let Some(g2) = caminho_squircle(rt, dentro, (raio - 0.5).max(0.0)) {
                if let Some(br) = pincel_a(rt, (0.0, 0.0, 0.0, 1.0), paleta.borda_escura * contorno) {
                    let _ = rt.DrawGeometry(&g2, &br, 1.0, None);
                }
            }
        }
        // Specular rim: lit corner opposite the pointer.
        if contorno > 0.001 {
            let (ux, uy) = match luz {
                Some(m) => m.direcao(r),
                None => (0.7071, 0.7071),
            };
            let (cx, cy) = r.centro();
            let kx = (cx - ux * r.w / 2.0).clamp(r.x, r.direita());
            let ky = (cy - uy * r.h / 2.0).clamp(r.y, r.baixo());
            let d = (r.w.min(r.h) * 0.5 + r.w.max(r.h) * 0.18) / std::f32::consts::SQRT_2;
            let ganho = if escuro { 0.75 } else { 0.95 } * contorno;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: cor((1.0, 1.0, 1.0, 1.0)) },
                D2D1_GRADIENT_STOP { position: 0.45, color: cor((1.0, 1.0, 1.0, 0.28)) },
                D2D1_GRADIENT_STOP { position: 1.0, color: cor((1.0, 1.0, 1.0, 0.0)) },
            ];
            if let Ok(colecao) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let lit_props = windows::Win32::Graphics::Direct2D::D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: kx, y: ky },
                    endPoint: D2D_POINT_2F { x: kx + ux * d, y: ky + uy * d },
                };
                let (bx, by) = (2.0 * cx - kx, 2.0 * cy - ky);
                let back_props = windows::Win32::Graphics::Direct2D::D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: bx, y: by },
                    endPoint: D2D_POINT_2F { x: bx - ux * d, y: by - uy * d },
                };
                if let (Ok(lit), Ok(back)) = (
                    rt.CreateLinearGradientBrush(&lit_props, None, &colecao),
                    rt.CreateLinearGradientBrush(&back_props, None, &colecao),
                ) {
                    for i in 0..2 {
                        let inn = 1.0 + i as f32;
                        let rr = r.encolher(inn);
                        if let Some(g) = caminho_squircle(rt, rr, (raio - inn).max(0.0)) {
                            let a = if i == 0 { 0.85 } else { 0.10 };
                            lit.SetOpacity((a * 0.42 * ganho).min(1.0));
                            let _ = rt.DrawGeometry(&g, &lit, 1.0, None);
                            back.SetOpacity((a * 0.20 * ganho).min(1.0));
                            let _ = rt.DrawGeometry(&g, &back, 1.0, None);
                        }
                    }
                }
            }
            // Ambient hairline so no side is ever edgeless.
            let a = (if paleta.claro {
                if escuro { 0.24 } else { 0.42 }
            } else if escuro {
                0.16
            } else {
                0.22
            }) * contorno;
            if let Some(g) = caminho_squircle(rt, r.encolher(1.0), (raio - 1.0).max(0.0)) {
                if let Some(br) = pincel_a(rt, (1.0, 1.0, 1.0, 1.0), a) {
                    let _ = rt.DrawGeometry(&g, &br, 1.0, None);
                }
            }
        }
    }
}

pub fn desenhar_circulo(rt: &ID2D1RenderTarget, cx: f32, cy: f32, raio: f32, c: (f32, f32, f32, f32)) {
    if let Some(br) = pincel(rt, c) {
        unsafe {
            let _ = rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: raio, radiusY: raio }, &br);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Alinhar {
    Esquerda,
    Centro,
    Direita,
}

pub fn desenhar_texto(
    rt: &ID2D1RenderTarget,
    texto: &str,
    r: Retangulo,
    tamanho: f32,
    negrito: bool,
    cor_t: (f32, f32, f32, f32),
    alinhar: Alinhar,
) {
    let Some(fmt) = crate::win::texto::formato(tamanho, negrito) else { return };
    let _ = unsafe {
        fmt.SetTextAlignment(match alinhar {
            Alinhar::Esquerda => DWRITE_TEXT_ALIGNMENT_LEADING,
            Alinhar::Centro => DWRITE_TEXT_ALIGNMENT_CENTER,
            Alinhar::Direita => DWRITE_TEXT_ALIGNMENT_TRAILING,
        });
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        fmt.SetParagraphAlignment(windows::Win32::Graphics::DirectWrite::DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
    };
    let Some(br) = pincel(rt, cor_t) else { return };
    let u: Vec<u16> = texto.encode_utf16().collect();
    unsafe {
        let _ = rt.DrawText(&u, &fmt, &rect_d2d(r), &br, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
    }
}

/// One-line text vertically centred in a rect of given height.
pub fn desenhar_texto_linha(
    rt: &ID2D1RenderTarget,
    texto: &str,
    x: f32,
    y_centro: f32,
    largura: f32,
    tamanho: f32,
    negrito: bool,
    cor_t: (f32, f32, f32, f32),
    alinhar: Alinhar,
) {
    desenhar_texto(rt, texto, Retangulo::novo(x, y_centro - tamanho * 0.75, largura, tamanho * 1.6), tamanho, negrito, cor_t, alinhar);
}

pub fn _alpha_ignore() -> D2D1_ALPHA_MODE {
    D2D1_ALPHA_MODE_IGNORE
}
pub fn _bitmap_props() -> D2D1_BITMAP_PROPERTIES {
    D2D1_BITMAP_PROPERTIES {
        pixelFormat: windows::Win32::Graphics::Direct2D::Common::D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
    }
}
pub fn _geo(_: &ID2D1Geometry) {}
