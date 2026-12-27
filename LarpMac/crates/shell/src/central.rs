//! Control Center panel: connectivity toggles (Wi-Fi / Bluetooth / AirDrop /
//! Focus), appearance (Dark Mode), Night Shift, and the Brightness / Sound
//! sliders. Volume rides the real Windows mixer through media keys;
//! brightness applies a gamma ramp and is persisted in ajustes.txt.
//! AirDrop / Night Shift are shell-level toggles (Night Shift applies a
//! warm gamma ramp-tint on top of brightness).

use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::{self, Alinhar};

use std::cell::RefCell;

use crate::{com, dir_bin, guardar_ajustes, invalidar, Estado, Painel};

thread_local! {
    static HITS: RefCell<Vec<(Retangulo, Alvo)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Debug)]
pub struct CcState {
    pub wifi: bool,
    pub avion: bool,
    pub bluetooth: bool,
    pub airdrop: bool,
    pub foco: bool,
    pub night_shift: bool,
    pub brilho: u32,        // 40..100
    pub volume: u32,        // 0..100
    pub ultimo_volume: u32, // last value sent to the mixer (media keys are relative)
}

impl Default for CcState {
    fn default() -> Self {
        CcState { wifi: true, avion: false, bluetooth: true, airdrop: true, foco: false, night_shift: false, brilho: 85, volume: 60, ultimo_volume: 60 }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Alvo {
    Wifi,
    Avion,
    Bluetooth,
    Airdrop,
    Foco,
    Escuro,
    NightShift,
    BrilhoTrilha,
    VolumeTrilha,
    Ajustes,
    Captura,
    Forcar,
}

struct Hit {
    rect: Retangulo,
    alvo: Alvo,
}

fn tiles(st: &Estado) -> Vec<(Alvo, String, bool, String)> {
    vec![
        (Alvo::Wifi, "Wi-Fi".into(), st.cc.wifi && !st.cc.avion, if st.cc.avion { "Modo avião".into() } else if st.cc.wifi { "Conectado".into() } else { "Desligado".into() }),
        (Alvo::Bluetooth, "Bluetooth".into(), st.cc.bluetooth, if st.cc.bluetooth { "Ligado".into() } else { "Desligado".into() }),
        (Alvo::Airdrop, "AirDrop".into(), st.cc.airdrop, if st.cc.airdrop { "Somente contatos".into() } else { "Desligado".into() }),
        (Alvo::Foco, "Modo Foco".into(), st.cc.foco, if st.cc.foco { "Não perturbe".into() } else { "Desligado".into() }),
        (Alvo::Escuro, "Modo Escuro".into(), st.ajustes.escuro, if st.ajustes.escuro { "Ligado".into() } else { "Desligado".into() }),
        (Alvo::NightShift, "Night Shift".into(), st.cc.night_shift, if st.cc.night_shift { "Até o pôr do sol".into() } else { "Desligado".into() }),
        (Alvo::Avion, "Modo Avião".into(), st.cc.avion, if st.cc.avion { "Ligado".into() } else { "Desligado".into() }),
    ]
}

pub fn pintar(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: windows::Win32::Foundation::HWND) {
    let pal = st.paleta();
    crate::vidro_painel(rt, st, hwnd, Painel::Central, 26.0 * st.escala);
    let conteudo = crate::rect_painel_conteudo(hwnd, st.escala);
    let esc = st.escala;
    let mut hits: Vec<Hit> = Vec::new();
    // connectivity block (big card with 4 rows)
    let card = Retangulo::novo(conteudo.x, conteudo.y + 12.0 * esc, conteudo.w, 172.0 * esc);
    desenho::desenhar_vidro(rt, card, 20.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
    let lista = tiles(st);
    for (i, (alvo, rotulo, on, detalhe)) in lista.iter().enumerate() {
        if i >= 4 {
            break;
        }
        let y = card.y + 12.0 * esc + (i as f32) * 40.0 * esc;
        let cir = Retangulo::novo(card.x + 14.0 * esc, y, card.w - 28.0 * esc, 36.0 * esc);
        let cor = if *on { (0.05, 0.42, 0.95, 1.0) } else { (0.55, 0.55, 0.58, 1.0) };
        desenho::desenhar_circulo(rt, cir.x + 16.0 * esc, cir.y + 18.0 * esc, 15.0 * esc, cor);
        icone_tile(rt, *alvo, cir.x + 16.0 * esc, cir.y + 18.0 * esc, esc);
        desenho::desenhar_texto_linha(rt, rotulo, cir.x + 40.0 * esc, cir.y + 13.0 * esc, cir.w - 48.0 * esc, 14.0 * esc, true, pal.texto, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, detalhe, cir.x + 40.0 * esc, cir.y + 29.0 * esc, cir.w - 48.0 * esc, 11.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        hits.push(Hit { rect: cir, alvo: *alvo });
    }
    let mut y = card.y + card.h + 14.0 * esc;
    // appearance card: Escuro + Night Shift + Avião as three small tiles
    let tw = (conteudo.w - 20.0 * esc) / 3.0;
    for (k, alvo) in [(0, Alvo::Escuro), (1, Alvo::NightShift), (2, Alvo::Avion)] {
        let (_, rotulo, on, _) = &lista[4 + k];
        let r = Retangulo::novo(conteudo.x + (tw + 10.0 * esc) * k as f32, y, tw, 74.0 * esc);
        let cor = if *on { (0.05, 0.42, 0.95, 1.0) } else { (0.55, 0.55, 0.58, 1.0) };
        desenho::desenhar_vidro(rt, r, 18.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        desenho::desenhar_circulo(rt, r.x + 20.0 * esc, r.y + 22.0 * esc, 13.0 * esc, cor);
        icone_tile(rt, alvo, r.x + 20.0 * esc, r.y + 22.0 * esc, esc * 0.85);
        desenho::desenhar_texto_linha(rt, rotulo, r.x + 8.0 * esc, r.y + 56.0 * esc, r.w - 16.0 * esc, 12.0 * esc, *on, pal.texto, Alinhar::Esquerda);
        hits.push(Hit { rect: r, alvo });
    }
    y += 88.0 * esc;
    // sliders: brightness, sound
    y = desenhar_slider(rt, st, &mut hits, conteudo, y, "Brilho", st.cc.brilho, Alvo::BrilhoTrilha, esc, &pal);
    y += 12.0 * esc;
    let _ = desenhar_slider(rt, st, &mut hits, conteudo, y, "Som", st.cc.volume, Alvo::VolumeTrilha, esc, &pal);
    // bottom buttons
    let by = conteudo.y + conteudo.h - 52.0 * esc;
    let bw = (conteudo.w - 20.0 * esc) / 3.0;
    for (i, (rot, al)) in [(0, ( "Ajustes", Alvo::Ajustes)), (1, ("Captura", Alvo::Captura)), (2, ("Forçar Saída", Alvo::Forcar))] {
        let r = Retangulo::novo(conteudo.x + (bw + 10.0 * esc) * i as f32, by, bw, 40.0 * esc);
        desenho::desenhar_vidro(rt, r, 18.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        desenho::desenhar_texto_linha(rt, rot, r.x, r.y + r.h / 2.0, r.w, 13.0 * esc, true, pal.texto, Alinhar::Centro);
        hits.push(Hit { rect: r, alvo: al });
    }
    HITS.with(|c| *c.borrow_mut() = hits.into_iter().map(|h| (h.rect, h.alvo)).collect());
}

fn desenhar_slider(rt: &ID2D1RenderTarget, st: &Estado, hits: &mut Vec<Hit>, conteudo: Retangulo, y: f32, rotulo: &str, valor: u32, alvo: Alvo, esc: f32, pal: &larpmac_comum::tema::Paleta) -> f32 {
    let r = Retangulo::novo(conteudo.x, y, conteudo.w, 52.0 * esc);
    desenho::desenhar_vidro(rt, r, 18.0 * esc, pal, 0.0, None, None, st.ajustes.escuro);
    desenho::desenhar_texto_linha(rt, rotulo, r.x + 14.0 * esc, r.y + 16.0 * esc, r.w - 28.0 * esc, 13.0 * esc, true, pal.texto, Alinhar::Esquerda);
    // track
    let tx0 = r.x + 14.0 * esc;
    let tx1 = r.x + r.w - 14.0 * esc;
    let ty = r.y + 36.0 * esc;
    let frac = (valor as f32 / 100.0).clamp(0.0, 1.0);
    let kx = tx0 + (tx1 - tx0) * frac;
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor_a((0.5, 0.5, 0.55, 1.0), 0.5)) {
            let _ = rt.FillRectangle(&desenho::rect_d2d(Retangulo::novo(tx0, ty - 3.0 * esc, tx1 - tx0, 6.0 * esc)), &br);
        }
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor((1.0, 1.0, 1.0, 1.0))) {
            let _ = rt.FillRectangle(&desenho::rect_d2d(Retangulo::novo(tx0, ty - 3.0 * esc, kx - tx0, 6.0 * esc)), &br);
        }
    }
    desenho::desenhar_circulo(rt, kx, ty, 9.0 * esc, (1.0, 1.0, 1.0, 1.0));
    hits.push(Hit { rect: Retangulo::novo(tx0, ty - 14.0 * esc, tx1 - tx0, 28.0 * esc), alvo });
    y + 52.0 * esc
}

fn icone_tile(rt: &ID2D1RenderTarget, alvo: Alvo, cx: f32, cy: f32, esc: f32) {
    let branco = (1.0, 1.0, 1.0, 1.0);
    match alvo {
        Alvo::Wifi => {
            // three concentric rings (signal glyph)
            for i in 0..3 {
                let r = (3.5 + i as f32 * 3.5) * esc;
                unsafe {
                    if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor(branco)) {
                        let _ = rt.DrawEllipse(
                            &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                                point: windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F { x: cx, y: cy + 6.0 * esc },
                                radiusX: r, radiusY: r * 0.82,
                            },
                            &br, 1.7 * esc, None,
                        );
                    }
                }
            }
            desenho::desenhar_circulo(rt, cx, cy + 6.0 * esc, 1.8 * esc, branco);
        }
        Alvo::Bluetooth => {
            desenho::desenhar_texto_linha(rt, "ᛒ", cx - 8.0 * esc, cy, 16.0 * esc, 16.0 * esc, true, branco, Alinhar::Centro);
        }
        Alvo::Airdrop => {
            desenho::desenhar_texto_linha(rt, "◎", cx - 9.0 * esc, cy, 18.0 * esc, 16.0 * esc, false, branco, Alinhar::Centro);
        }
        Alvo::Foco => {
            desenho::desenhar_texto_linha(rt, "☾", cx - 9.0 * esc, cy, 18.0 * esc, 16.0 * esc, false, branco, Alinhar::Centro);
        }
        Alvo::Escuro => {
            desenho::desenhar_texto_linha(rt, "◐", cx - 9.0 * esc, cy, 18.0 * esc, 16.0 * esc, false, branco, Alinhar::Centro);
        }
        Alvo::NightShift => {
            desenho::desenhar_texto_linha(rt, "☀", cx - 9.0 * esc, cy, 18.0 * esc, 16.0 * esc, false, branco, Alinhar::Centro);
        }
        Alvo::Avion => {
            desenho::desenhar_texto_linha(rt, "✈", cx - 9.0 * esc, cy, 18.0 * esc, 16.0 * esc, false, branco, Alinhar::Centro);
        }
        _ => {}
    }
}

pub fn clique(x: f32, y: f32) {
    let alvo = HITS.with(|c| c.borrow().iter().find(|(r, _)| r.contem(x, y)).map(|(_, a)| *a));
    let Some(alvo) = alvo else { return };
    let hwnd = com(|st| st.paineis.get(&Painel::Central).copied());
    match alvo {
        Alvo::Wifi => com(|st| {
            st.cc.wifi = !st.cc.wifi;
            if st.cc.wifi { st.cc.avion = false; }
        }),
        Alvo::Avion => com(|st| {
            st.cc.avion = !st.cc.avion;
            if st.cc.avion { st.cc.wifi = false; st.cc.bluetooth = false; }
        }),
        Alvo::Bluetooth => com(|st| st.cc.bluetooth = !st.cc.bluetooth),
        Alvo::Airdrop => com(|st| st.cc.airdrop = !st.cc.airdrop),
        Alvo::Foco => com(|st| st.cc.foco = !st.cc.foco),
        Alvo::NightShift => com(|st| {
            st.cc.night_shift = !st.cc.night_shift;
            aplicar_brilho_e_shift(st);
        }),
        Alvo::Escuro => com(|st| {
            st.ajustes.escuro = !st.ajustes.escuro;
            guardar_ajustes(st);
        }),
        Alvo::BrilhoTrilha => deslizar(Alvo::BrilhoTrilha, x),
        Alvo::VolumeTrilha => deslizar(Alvo::VolumeTrilha, x),
        Alvo::Ajustes => {
            crate::fechar_paineis(None);
            let _ = crate::apps_lista::lancar_caminho(&dir_bin().join(larpmac_comum::nomes::SETTINGS_EXE));
            return;
        }
        Alvo::Captura => {
            crate::fechar_paineis(None);
            let _ = crate::apps_lista::lancar_caminho(&dir_bin().join(larpmac_comum::nomes::SCREENSHOT_EXE));
            return;
        }
        Alvo::Forcar => {
            crate::fechar_paineis(None);
            let _ = crate::apps_lista::lancar_caminho(&dir_bin().join(larpmac_comum::nomes::FORCEQUIT_EXE));
            return;
        }
    }
    if let Some(h) = hwnd {
        invalidar(h);
    }
    if matches!(alvo, Alvo::Escuro) {
        crate::invalidar_tudo();
    }
}

fn deslizar(alvo: Alvo, x: f32) {
    com(|st| {
        let esc = st.escala;
        let conteudo = crate::rect_painel_conteudo(st.paineis.get(&Painel::Central).copied().unwrap_or(windows::Win32::Foundation::HWND::default()), esc);
        let tx0 = conteudo.x + 14.0 * esc;
        let tx1 = conteudo.x + conteudo.w - 14.0 * esc;
        let frac = ((x - tx0) / (tx1 - tx0)).clamp(0.0, 1.0);
        match alvo {
            Alvo::BrilhoTrilha => {
                st.cc.brilho = (40.0 + frac * 60.0) as u32;
                aplicar_brilho_e_shift(st);
            }
            Alvo::VolumeTrilha => {
                let novo = (frac * 100.0) as u32;
                let ant = st.cc.ultimo_volume;
                st.cc.volume = novo;
                st.cc.ultimo_volume = novo;
                crate::enviar_volume(novo, ant);
            }
            _ => {}
        }
    });
    if let Some(h) = com(|st| st.paineis.get(&Painel::Central).copied()) {
        invalidar(h);
    }
}

fn aplicar_brilho_e_shift(st: &mut Estado) {
    // gamma ramp at brilho%, warm-shifted when Night Shift is on
    let pct = st.cc.brilho.min(100) as f32 / 100.0;
    let (mut r, mut g, mut b) = (pct, pct, pct);
    if st.cc.night_shift {
        g *= 0.88;
        b *= 0.72;
    }
    let _ = (&mut r, &mut g, &mut b);
    crate::aplicar_brilho_gamma(r, g, b);
    st.ajustes.extra.insert("cc_brilho".into(), st.cc.brilho.to_string());
    st.ajustes.extra.insert("cc_volume".into(), st.cc.volume.to_string());
    let _ = st.ajustes.salvar();
}
