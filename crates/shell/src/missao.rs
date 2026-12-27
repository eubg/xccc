//! Mission Control: fullscreen overview of every top-level window as a live
//! thumbnail (real captured pixels), Spaces row on top, Stage Manager strip
//! on the left. Click a thumbnail to focus it; Esc or clicking empty space
//! closes. Triggered by Ctrl+↑, F3, the Window menu, or the Dock-less hotkey.

use std::collections::HashMap;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::{self, Alinhar};

use crate::apps_lista::{self, JanelaTopo};
use crate::{com, fechar_paineis, rect_cliente, Estado, Painel};

#[derive(Default)]
pub struct MissaoState {
    pub janelas: Vec<JanelaTopo>,
    pub thumbs: HashMap<isize, ID2D1Bitmap>,
    pub hits: Vec<(Retangulo, HWND)>,
    pub espaco_atual: usize,
}

fn chave(h: HWND) -> isize {
    h.0 as isize
}

/// Refresh the window list + thumbnails. Called when the panel is shown.
pub fn ao_abrir(st: &mut Estado) {
    st.missao.janelas = apps_lista::janelas_topo();
    st.missao.thumbs.clear();
    st.missao.espaco_atual = 0;
    let Some(&hwnd) = st.paineis.get(&Painel::Missao) else { return };
    let Some(rt) = crate::obter_rt(st, hwnd) else { return };
    for j in st.missao.janelas.clone().iter() {
        if let Some(r) = apps_lista::retangulo(j.hwnd) {
            if r.right > r.left && r.bottom > r.top {
                if let Some(bmp) = larpmac_comum::win::captura::capturar_fundo(&rt, r.left, r.top, r.right - r.left, r.bottom - r.top) {
                    st.missao.thumbs.insert(chave(j.hwnd), bmp);
                }
            }
        }
    }
}

pub fn pintar(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let (w, h) = rect_cliente(hwnd);
    let (w, h) = (w as f32, h as f32);
    let esc = st.escala;
    let pal = st.paleta();
    // dim backdrop
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor((0.03, 0.03, 0.06, 0.72))) {
            let _ = rt.FillRectangle(&desenho::rect_d2d(Retangulo::novo(0.0, 0.0, w, h)), &br);
        }
    }
    if st.missao.janelas.is_empty() {
        desenho::desenhar_texto_linha(rt, "Mission Control", w / 2.0 - 200.0 * esc, 60.0 * esc, 400.0 * esc, 20.0 * esc, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        desenho::desenhar_texto_linha(rt, "Nenhuma janela aberta", w / 2.0 - 200.0 * esc, 110.0 * esc, 400.0 * esc, 14.0 * esc, false, (1.0, 1.0, 1.0, 0.7), Alinhar::Centro);
        return;
    }
    // spaces row
    let spaces = ["Desktop 1", "Desktop 2", "Desktop 3", "Desktop 4"];
    let sw_ = 150.0 * esc;
    let gap = 14.0 * esc;
    let total = spaces.len() as f32 * sw_ + (spaces.len() as f32 - 1.0) * gap;
    let mut x = (w - total) / 2.0;
    for (i, nome) in spaces.iter().enumerate() {
        let r = Retangulo::novo(x, 18.0 * esc, sw_, 84.0 * esc);
        let atual = i == st.missao.espaco_atual;
        if atual {
            desenho::desenhar_vidro(rt, r, 12.0 * esc, &pal, st.ajustes.vidro_contorno, None, None, st.ajustes.escuro);
        } else {
            desenho::desenhar_vidro(rt, r, 12.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        }
        desenho::desenhar_texto_linha(rt, nome, r.x, r.y + r.h - 12.0 * esc, r.w, 12.0 * esc, atual, pal.texto, Alinhar::Centro);
        x += sw_ + gap;
    }
    // Stage Manager strip (left): recent apps
    let strip_w = 92.0 * esc;
    let strip = Retangulo::novo(14.0 * esc, 130.0 * esc, strip_w, (h - 160.0 * esc).max(0.0));
    desenho::desenhar_vidro(rt, strip, 18.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
    desenho::desenhar_texto_linha(rt, "Stage", strip.x + 6.0 * esc, strip.y + 18.0 * esc, strip.w - 12.0 * esc, 11.0 * esc, true, pal.texto_dim, Alinhar::Centro);
    // window grid
    let area = Retangulo::novo(strip.x + strip.w + 24.0 * esc, 90.0 * esc, w - strip.x - strip.w - 48.0 * esc, h - 120.0 * esc);
    let n = st.missao.janelas.len();
    let cols = ((n as f32).sqrt().ceil() as usize).max(1);
    let rows = (n + cols - 1) / cols;
    let gapx = 22.0 * esc;
    let gapy = 34.0 * esc;
    let cw = (area.w - gapx * (cols as f32 - 1.0)) / cols as f32;
    let ch = (area.h - gapy * (rows as f32 - 1.0)) / rows as f32;
    let mut hits: Vec<(Retangulo, HWND)> = Vec::new();
    for (i, j) in st.missao.janelas.clone().iter().enumerate() {
        let c = (i % cols) as f32;
        let r_ = (i / cols) as f32;
        let cx = area.x + c * (cw + gapx);
        let cy = area.y + r_ * (ch + gapy);
        let cell = Retangulo::novo(cx, cy, cw, ch - 26.0 * esc);
        // frame
        desenho::desenhar_vidro(rt, cell, 14.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        if let Some(bmp) = st.missao.thumbs.get(&chave(j.hwnd)) {
            unsafe {
                let dest = desenho::rect_d2d(cell.encolher(5.0 * esc));
                let _ = rt.DrawBitmap(bmp, Some(&dest), 1.0, desenho::interp_linear(), None);
            }
        } else {
            let inicial: String = j.titulo.chars().take(1).collect();
            desenho::desenhar_circulo(rt, cell.x + cell.w / 2.0, cell.y + cell.h / 2.0, 22.0 * esc, pal.acento);
            desenho::desenhar_texto(rt, &inicial, Retangulo::novo(cell.x, cell.y + cell.h / 2.0 - 16.0 * esc, cell.w, 32.0 * esc), 24.0 * esc, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        }
        let titulo: String = j.titulo.chars().take(48).collect();
        desenho::desenhar_texto_linha(rt, &titulo, cell.x, cell.y + cell.h + 14.0 * esc, cell.w, 12.0 * esc, false, (1.0, 1.0, 1.0, 0.95), Alinhar::Centro);
        hits.push((cell, j.hwnd));
    }
    st.missao.hits = hits;
}

pub fn clique(x: f32, y: f32) {
    let hits = com(|st| st.missao.hits.clone());
    if let Some((_, h)) = hits.iter().find(|(r, _)| r.contem(x, y)) {
        let alvo = *h;
        fechar_paineis(None);
        apps_lista::focar_janela(alvo);
        return;
    }
    // spaces row click (top area)
    let esc = com(|st| st.escala);
    if y < 110.0 * esc {
        com(|st| {
            let (w, _) = rect_cliente(*st.paineis.get(&Painel::Missao).unwrap_or(&HWND::default()));
            let sw_ = 150.0 * esc;
            let gap = 14.0 * esc;
            let total = 4.0 * sw_ + 3.0 * gap;
            let x0 = (w as f32 - total) / 2.0;
            let idx = ((x - x0) / (sw_ + gap)) as i32;
            if (0..4).contains(&idx) {
                st.missao.espaco_atual = idx as usize;
            }
        });
        if let Some(h) = com(|st| st.paineis.get(&Painel::Missao).copied()) {
            crate::invalidar(h);
        }
        return;
    }
    fechar_paineis(None);
}
