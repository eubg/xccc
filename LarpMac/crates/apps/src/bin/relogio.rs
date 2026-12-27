#![windows_subsystem = "windows"]
//! Relógio — world clock (analog), stopwatch and countdown timer.

use std::time::{Duration, Instant};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Mundiais,
    Cronometro,
    Temporizador,
}

struct App {
    modo: Modo,
    botoes: Vec<(Retangulo, String)>,
    cro_inicio: Option<Instant>,
    cro_base: Duration,
    temp_minutos_txt: String,
    temp_restante: Option<Instant>,
    temp_total: Duration,
    temp_tocado: bool,
    campo_foco: bool,
}

fn agora_local() -> (i32, i32, i32) {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (st.wHour as i32, st.wMinute as i32, st.wSecond as i32)
}

fn utc_agora() -> (i32, i32, i32) {
    let st = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    (st.wHour as i32, st.wMinute as i32, st.wSecond as i32)
}

fn desenhar_relogio_analogico(d: &mut Desenho, cx: f32, cy: f32, raio: f32, h: i32, m: i32, s: i32) {
    d.circulo(cx, cy, raio, (0.16, 0.16, 0.20, 0.85));
    d.circulo(cx, cy, raio * 0.94, (0.98, 0.98, 0.99, 1.0));
    // hour ticks
    for i in 0..12 {
        let ang = (i as f32) * std::f32::consts::TAU / 12.0 - std::f32::consts::FRAC_PI_2;
        let interno = raio * if i % 3 == 0 { 0.80 } else { 0.87 };
        let x1 = cx + ang.cos() * interno;
        let y1 = cy + ang.sin() * interno;
        let x2 = cx + ang.cos() * raio * 0.92;
        let y2 = cy + ang.sin() * raio * 0.92;
        ponteiro_grosso(d, x1, y1, x2, y2, if i % 3 == 0 { 3.0 } else { 1.5 }, (0.2, 0.2, 0.24, 1.0));
    }
    let ha = ((h % 12) as f32 + m as f32 / 60.0) * std::f32::consts::TAU / 12.0 - std::f32::consts::FRAC_PI_2;
    let ma = (m as f32 + s as f32 / 60.0) * std::f32::consts::TAU / 60.0 - std::f32::consts::FRAC_PI_2;
    let sa = s as f32 * std::f32::consts::TAU / 60.0 - std::f32::consts::FRAC_PI_2;
    ponteiro_grosso(d, cx, cy, cx + ha.cos() * raio * 0.50, cy + ha.sin() * raio * 0.50, 5.0, (0.15, 0.15, 0.18, 1.0));
    ponteiro_grosso(d, cx, cy, cx + ma.cos() * raio * 0.74, cy + ma.sin() * raio * 0.74, 3.5, (0.15, 0.15, 0.18, 1.0));
    ponteiro_grosso(d, cx, cy, cx + sa.cos() * raio * 0.82, cy + sa.sin() * raio * 0.82, 1.6, (0.95, 0.25, 0.20, 1.0));
    d.circulo(cx, cy, 4.0, (0.15, 0.15, 0.18, 1.0));
}

fn ponteiro_grosso(d: &mut Desenho, x1: f32, y1: f32, x2: f32, y2: f32, esp: f32, cor: (f32, f32, f32, f32)) {
    unsafe {
        if let Ok(br) = larpmac_comum::win::desenho::pincel_solido(d.rt, &larpmac_comum::win::desenho::cor(cor)) {
            use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
            let _ = d.rt.DrawLine(D2D_POINT_2F { x: x1, y: y1 }, D2D_POINT_2F { x: x2, y: y2 }, &br, esp, None);
        }
    }
}

fn formatar_duracao(dur: Duration) -> String {
    let s = dur.as_secs();
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    let cs = (dur.subsec_millis() / 10) as u64;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}.{cs:02}")
    } else {
        format!("{m:02}:{sec:02}.{cs:02}")
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        // mode segmented control
        let seg_w = 360.0;
        let seg_x = (w - seg_w) / 2.0;
        let seg_y = 14.0;
        d.vidro(Retangulo::novo(seg_x, seg_y, seg_w, 34.0), 10.0);
        for (i, (rot, modo)) in [("Mundiais", Modo::Mundiais), ("Cronômetro", Modo::Cronometro), ("Temporizador", Modo::Temporizador)].iter().enumerate() {
            let bw = seg_w / 3.0;
            let r = Retangulo::novo(seg_x + bw * i as f32 + 3.0, seg_y + 3.0, bw - 6.0, 28.0);
            let ativo = self.modo == *modo;
            if ativo {
                d.retangulo(r, 8.0, (0.55, 0.55, 0.58, 0.5));
            }
            d.texto_linha(rot, r.x, r.y + 14.0, r.w, 13.0, ativo, d.paleta.texto, Alinhar::Centro);
            self.botoes.push((r, format!("modo:{i}")));
        }
        match self.modo {
            Modo::Mundiais => {
                // local clock big + world cities
                let (lh, lm, ls) = agora_local();
                let (uh, um, us) = utc_agora();
                let cidades: [(&str, i32); 5] = [("Local", 0), ("São Paulo", -3), ("Nova York", -4), ("Lisboa", 1), ("Tóquio", 9)];
                let off_local = {
                    // derive local offset bucketed to hours (display only)
                    let mut diff = lh - uh;
                    if diff > 12 {
                        diff -= 24;
                    } else if diff < -12 {
                        diff += 24;
                    }
                    diff
                };
                let cw = 150.0;
                let gap = 18.0;
                let total = 5.0 * cw + 4.0 * gap;
                let x0 = (w - total) / 2.0;
                for (i, (nome, off)) in cidades.iter().enumerate() {
                    let o = if *nome == "Local" { off_local } else { *off };
                    let total_h = ((uh + o) % 24 + 24) % 24;
                    let x = x0 + (i as f32) * (cw + gap);
                    desenhar_relogio_analogico(d, x + cw / 2.0, 190.0, 62.0, total_h, um, us);
                    d.texto_linha(nome, x, 272.0, cw, 14.0, true, d.paleta.texto, Alinhar::Centro);
                    d.texto_linha(&format!("{:02}:{:02}", total_h, um), x, 292.0, cw, 12.0, false, d.paleta.texto_dim, Alinhar::Centro);
                }
                let _ = (lm, ls);
            }
            Modo::Cronometro => {
                let decorrido = self.cro_base + self.cro_inicio.map(|t| t.elapsed()).unwrap_or(Duration::ZERO);
                let (lh, lm, ls) = agora_local();
                desenhar_relogio_analogico(d, w / 2.0, 180.0, 95.0, lh, lm, ls);
                d.texto_linha(&formatar_duracao(decorrido), 0.0, 320.0, w, 34.0, false, d.paleta.texto, Alinhar::Centro);
                let rodando = self.cro_inicio.is_some();
                let b1 = Retangulo::novo(w / 2.0 - 130.0, 370.0, 120.0, 40.0);
                d.vidro(b1, 12.0);
                d.texto_linha(if rodando { "Pausar" } else { "Iniciar" }, b1.x, b1.y + 20.0, b1.w, 14.0, true, d.paleta.texto, Alinhar::Centro);
                self.botoes.push((b1, "cro_toggle".into()));
                let b2 = Retangulo::novo(w / 2.0 + 10.0, 370.0, 120.0, 40.0);
                d.vidro(b2, 12.0);
                d.texto_linha("Zerar", b2.x, b2.y + 20.0, b2.w, 14.0, true, d.paleta.texto, Alinhar::Centro);
                self.botoes.push((b2, "cro_reset".into()));
            }
            Modo::Temporizador => {
                let restante = self.temp_restante.map(|t| {
                    let agora = Instant::now();
                    if t > agora { t - agora } else { Duration::ZERO }
                });
                let mostrar = match restante {
                    Some(dur) => formatar_duracao(dur),
                    None => {
                        let minutos: u64 = self.temp_minutos_txt.parse().unwrap_or(0);
                        format!("{minutos}:00")
                    }
                };
                d.texto_linha(&mostrar, 0.0, 170.0, w, 52.0, false, d.paleta.texto, Alinhar::Centro);
                if restante.is_some() {
                    d.texto_linha(if restante.unwrap().is_zero() { "Tempo esgotado!" } else { "contando…" }, 0.0, 230.0, w, 14.0, false, d.paleta.texto_dim, Alinhar::Centro);
                } else {
                    let campo = Retangulo::novo(w / 2.0 - 110.0, 240.0, 220.0, 36.0);
                    d.vidro(campo, 10.0);
                    let t = if self.temp_minutos_txt.is_empty() { "minutos".to_string() } else { self.temp_minutos_txt.clone() };
                    let cor = if self.temp_minutos_txt.is_empty() { d.paleta.texto_dim } else { d.paleta.texto };
                    d.texto_linha(&t, campo.x, campo.y + 18.0, campo.w, 15.0, false, cor, Alinhar::Centro);
                    self.botoes.push((campo, "temp_campo".into()));
                }
                let rodando = self.temp_restante.is_some();
                let b1 = Retangulo::novo(w / 2.0 - 130.0, 300.0, 120.0, 40.0);
                if rodando {
                    d.retangulo(b1, 12.0, (0.92, 0.30, 0.25, 1.0));
                    d.texto_linha("Cancelar", b1.x, b1.y + 20.0, b1.w, 14.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
                } else {
                    d.vidro(b1, 12.0);
                    d.texto_linha("Iniciar", b1.x, b1.y + 20.0, b1.w, 14.0, true, d.paleta.texto, Alinhar::Centro);
                }
                self.botoes.push((b1, "temp_toggle".into()));
            }
        }
        let _ = h;
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "modo:0" => self.modo = Modo::Mundiais,
                    "modo:1" => self.modo = Modo::Cronometro,
                    "modo:2" => self.modo = Modo::Temporizador,
                    "cro_toggle" => {
                        if let Some(t) = self.cro_inicio.take() {
                            self.cro_base += t.elapsed();
                        } else {
                            self.cro_inicio = Some(Instant::now());
                        }
                    }
                    "cro_reset" => {
                        self.cro_inicio = None;
                        self.cro_base = Duration::ZERO;
                    }
                    "temp_campo" => self.campo_foco = true,
                    "temp_toggle" => {
                        if self.temp_restante.is_some() {
                            self.temp_restante = None;
                            self.temp_tocado = false;
                        } else {
                            let minutos: u64 = self.temp_minutos_txt.parse().unwrap_or(0);
                            if minutos > 0 {
                                self.temp_total = Duration::from_secs(minutos * 60);
                                self.temp_restante = Some(Instant::now() + self.temp_total);
                                self.temp_tocado = false;
                                self.campo_foco = false;
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if self.modo == Modo::Temporizador && self.campo_foco {
            if c.is_ascii_digit() && self.temp_minutos_txt.len() < 4 {
                self.temp_minutos_txt.push(c);
            }
        }
    }
    fn tecla(&mut self, vk: u32) {
        if vk == 0x08 && self.modo == Modo::Temporizador && self.campo_foco {
            self.temp_minutos_txt.pop();
        }
    }
    fn temporizador(&mut self) {
        if self.modo == Modo::Temporizador {
            if let Some(fim) = self.temp_restante {
                if Instant::now() >= fim && !self.temp_tocado {
                    self.temp_tocado = true;
                    for _ in 0..3 {
                        unsafe {
                            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(windows::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION);
                        }
                    }
                }
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn main() {
    let app = App {
        modo: Modo::Mundiais,
        botoes: Vec::new(),
        cro_inicio: None,
        cro_base: Duration::ZERO,
        temp_minutos_txt: String::new(),
        temp_restante: None,
        temp_total: Duration::ZERO,
        temp_tocado: false,
        campo_foco: false,
    };
    std::process::exit(rodar("Relógio", "LarpMacClock", 900.0, 460.0, app));
}
