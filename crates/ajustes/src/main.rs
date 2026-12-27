#![windows_subsystem = "windows"]
//! LarpMacSettings — Ajustes do Sistema. Sections: Aparência (themes +
//! Liquid Glass controls), Mesa e Dock, Sistema (registry-backed toggles
//! with exact restore) and Sobre. Every change writes ajustes.txt and
//! broadcasts WM_SETTINGCHANGE; the shell picks it up within a second.

use std::path::PathBuf;

use larpmac_comum::ajustes::Ajustes;
use larpmac_comum::win::desenho;
use larpmac_comum::nomes;
use larpmac_comum::tema::Tema;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::{desenho::Alinhar, janela::{rodar, Desenho, ManejadorApp}, registro};

#[derive(Clone, Copy, PartialEq)]
enum Secao {
    Aparencia,
    Dock,
    Sistema,
    Sobre,
}

#[derive(Clone, Copy, PartialEq)]
enum Acao {
    Secao(Secao),
    Tema(Tema),
    Alternar(Alt),
    Slider(Slider),
    RestaurarWindows,
    Desinstalar,
    LimparDock,
}

#[derive(Clone, Copy, PartialEq)]
enum Alt {
    Escuro,
    VidroReal,
    ReduzirTransp,
    Tingido,
    DockMagnificar,
    DockAutohide,
    RelogioSegundos,
    TitulosMac,
    EsconderTelas,
    CrashMac,
    FinderPadrao,
    SubstituirShell,
    RedirecionarMs,
}

#[derive(Clone, Copy, PartialEq)]
enum Slider {
    Contorno,
    Refracao,
    DockTamanho,
}

struct App {
    ajustes: Ajustes,
    secao: Secao,
    hits: Vec<(Retangulo, Acao)>,
    arrastando: Option<Slider>,
    botoes_mouse: bool,
    sobre: bool,
}

impl App {
    fn novo(sobre: bool) -> App {
        App { ajustes: Ajustes::carregar(), secao: if sobre { Secao::Sobre } else { Secao::Aparencia }, hits: Vec::new(), arrastando: None, botoes_mouse: false, sobre }
    }
    fn salvar(&mut self) {
        let _ = self.ajustes.salvar();
        registro::avisar_windows();
    }
    fn alternar(&mut self, a: Alt) {
        match a {
            Alt::Escuro => self.ajustes.escuro = !self.ajustes.escuro,
            Alt::VidroReal => self.ajustes.vidro_real = !self.ajustes.vidro_real,
            Alt::ReduzirTransp => self.ajustes.reduzir_transparencia = !self.ajustes.reduzir_transparencia,
            Alt::Tingido => self.ajustes.tingido = !self.ajustes.tingido,
            Alt::DockMagnificar => self.ajustes.dock_magnificar = !self.ajustes.dock_magnificar,
            Alt::DockAutohide => self.ajustes.dock_autohide = !self.ajustes.dock_autohide,
            Alt::RelogioSegundos => self.ajustes.mostrar_relogio_segundos = !self.ajustes.mostrar_relogio_segundos,
            Alt::TitulosMac => self.ajustes.titulos_mac = !self.ajustes.titulos_mac,
            Alt::EsconderTelas => {
                self.ajustes.esconder_telas_windows = !self.ajustes.esconder_telas_windows;
                let ligar = self.ajustes.esconder_telas_windows;
                let _ = registro::aplicar(&mut self.ajustes, &registro::lista_esconder(), ligar);
            }
            Alt::CrashMac => {
                self.ajustes.crash_mac = !self.ajustes.crash_mac;
                let ligar2 = self.ajustes.crash_mac;
                let _ = registro::aplicar(&mut self.ajustes, &registro::lista_crash(), ligar2);
            }
            Alt::FinderPadrao => {
                self.ajustes.finder_padrao = !self.ajustes.finder_padrao;
                let bin = dir_do_exe();
                let finder = bin.join(nomes::FINDER_EXE);
                let dados = dir_dados();
                if self.ajustes.finder_padrao {
                    registro::instalar_finder_padrao(&finder, &dados);
                } else {
                    registro::restaurar_finder_padrao(&dados);
                }
            }
            Alt::SubstituirShell => {
                self.ajustes.substituir_shell = !self.ajustes.substituir_shell;
                let shell = dir_do_exe().join(nomes::SHELL_EXE);
                if self.ajustes.substituir_shell {
                    registro::definir_shell_winlogon(&mut self.ajustes, &shell);
                } else {
                    registro::restaurar_shell_winlogon(&mut self.ajustes);
                }
            }
            Alt::RedirecionarMs => {
                self.ajustes.redirecionar_ms_settings = !self.ajustes.redirecionar_ms_settings;
                let settings = dir_do_exe().join(nomes::SETTINGS_EXE);
                if self.ajustes.redirecionar_ms_settings {
                    registro::definir_ms_settings(&settings);
                } else {
                    registro::restaurar_ms_settings();
                }
            }
        }
        self.salvar();
    }
    fn valor_alt(&self, a: Alt) -> bool {
        match a {
            Alt::Escuro => self.ajustes.escuro,
            Alt::VidroReal => self.ajustes.vidro_real,
            Alt::ReduzirTransp => self.ajustes.reduzir_transparencia,
            Alt::Tingido => self.ajustes.tingido,
            Alt::DockMagnificar => self.ajustes.dock_magnificar,
            Alt::DockAutohide => self.ajustes.dock_autohide,
            Alt::RelogioSegundos => self.ajustes.mostrar_relogio_segundos,
            Alt::TitulosMac => self.ajustes.titulos_mac,
            Alt::EsconderTelas => self.ajustes.esconder_telas_windows,
            Alt::CrashMac => self.ajustes.crash_mac,
            Alt::FinderPadrao => self.ajustes.finder_padrao,
            Alt::SubstituirShell => self.ajustes.substituir_shell,
            Alt::RedirecionarMs => self.ajustes.redirecionar_ms_settings,
        }
    }
}

fn dir_do_exe() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}
fn dir_dados() -> PathBuf {
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(v).join(nomes::DATA_SUBDIR);
    }
    PathBuf::from(".larpmac")
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.hits.clear();
        let pal = d.paleta;
        let w = d.largura;
        let h = d.altura;
        // sidebar
        let sb = Retangulo::novo(0.0, 0.0, 200.0, h);
        d.vidro(sb, 0.0);
        let mut y = 18.0;
        self.secao_botao(d, 10.0, &mut y, "Aparência", Secao::Aparencia);
        self.secao_botao(d, 10.0, &mut y, "Mesa e Dock", Secao::Dock);
        self.secao_botao(d, 10.0, &mut y, "Sistema", Secao::Sistema);
        self.secao_botao(d, 10.0, &mut y, "Sobre", Secao::Sobre);
        let _ = pal;
        // content
        let cx = 220.0;
        let cw = w - cx - 20.0;
        match self.secao {
            Secao::Aparencia => self.pagina_aparencia(d, cx, cw),
            Secao::Dock => self.pagina_dock(d, cx, cw),
            Secao::Sistema => self.pagina_sistema(d, cx, cw),
            Secao::Sobre => self.pagina_sobre(d, cx, cw),
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        // sliders first (capture drag)
        for (r, a) in self.hits.clone() {
            if r.contem(x, y) {
                match a {
                    Acao::Slider(s) => {
                        self.arrastando = Some(s);
                        self.def_slider(s, x);
                        return;
                    }
                    Acao::Secao(s) => self.secao = s,
                    Acao::Tema(t) => {
                        self.ajustes.tema = t;
                        self.salvar();
                    }
                    Acao::Alternar(alt) => self.alternar(alt),
                    Acao::RestaurarWindows => restaurar_windows(),
                    Acao::Desinstalar => desinstalar(),
                    Acao::LimparDock => {
                        self.ajustes.dock_pinned.clear();
                        self.salvar();
                    }
                }
                return;
            }
        }
    }
    fn mover(&mut self, x: f32, _y: f32) {
        if let Some(s) = self.arrastando {
            self.def_slider(s, x);
        }
    }
    fn temporizador(&mut self) {
        // end slider drag when the button is released (no mouse-up callback)
        unsafe {
            let down = windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x01) as u16 & 0x8000 != 0;
            if !down && self.arrastando.is_some() {
                self.arrastando = None;
                self.salvar();
            }
        }
        let _ = self.botoes_mouse;
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

impl App {
    fn def_slider(&mut self, s: Slider, x: f32) {
        // track starts at hits rect left, width known from paint (200 DIP)
        // We stored it in hits; recompute fraction from the stored rect.
        if let Some((r, _)) = self.hits.iter().find(|(_, a)| *a == Acao::Slider(s)) {
            let frac = ((x - r.x) / r.w).clamp(0.0, 1.0);
            match s {
                Slider::Contorno => self.ajustes.vidro_contorno = frac * 2.0,
                Slider::Refracao => self.ajustes.refracao = frac,
                Slider::DockTamanho => self.ajustes.dock_tamanho = 0.5 + frac * 1.1,
            }
        }
    }
    fn secao_botao(&mut self, d: &mut Desenho, x: f32, y: &mut f32, rotulo: &str, s: Secao) {
        let r = Retangulo::novo(x, *y, 180.0, 34.0);
        if self.secao == s {
            d.vidro(r, 10.0);
        }
        d.texto_linha(rotulo, r.x + 14.0, r.y + 17.0, r.w - 20.0, 14.0, self.secao == s, d.paleta.texto, Alinhar::Esquerda);
        self.hits.push((r, Acao::Secao(s)));
        *y += 40.0;
    }
    fn titulo_pagina(&self, d: &mut Desenho, cx: f32, texto: &str) -> f32 {
        d.texto_linha(texto, cx, 34.0, 400.0, 24.0, true, d.paleta.texto, Alinhar::Esquerda);
        58.0
    }
    fn toggle(&mut self, d: &mut Desenho, cx: f32, cw: f32, y: &mut f32, rotulo: &str, detalhe: &str, alt: Alt) {
        let ativo = self.valor_alt(alt);
        let card = Retangulo::novo(cx, *y, cw, 54.0);
        d.vidro(card, 14.0);
        d.texto_linha(rotulo, card.x + 16.0, card.y + 20.0, card.w - 90.0, 14.0, true, d.paleta.texto, Alinhar::Esquerda);
        if !detalhe.is_empty() {
            d.texto_linha(detalhe, card.x + 16.0, card.y + 38.0, card.w - 90.0, 11.5, false, d.paleta.texto_dim, Alinhar::Esquerda);
        }
        // switch
        let sw = Retangulo::novo(card.x + card.w - 62.0, card.y + 13.0, 48.0, 28.0);
        let cor = if ativo { (0.20, 0.78, 0.35, 1.0) } else { (0.55, 0.55, 0.58, 0.9) };
        d.retangulo(sw, 14.0, cor);
        d.circulo(sw.x + if ativo { 34.0 } else { 14.0 }, sw.y + 14.0, 11.0, (1.0, 1.0, 1.0, 1.0));
        self.hits.push((card, Acao::Alternar(alt)));
        *y += 62.0;
    }
    fn slider(&mut self, d: &mut Desenho, cx: f32, cw: f32, y: &mut f32, rotulo: &str, valor_txt: String, frac: f32, s: Slider) {
        let card = Retangulo::novo(cx, *y, cw, 60.0);
        d.vidro(card, 14.0);
        d.texto_linha(rotulo, card.x + 16.0, card.y + 18.0, card.w - 120.0, 13.5, true, d.paleta.texto, Alinhar::Esquerda);
        d.texto_linha(&valor_txt, card.x + card.w - 110.0, card.y + 18.0, 94.0, 13.0, false, d.paleta.texto_dim, Alinhar::Direita);
        let tr = Retangulo::novo(card.x + 16.0, card.y + 38.0, card.w - 32.0, 16.0);
        // track
        d.retangulo(Retangulo::novo(tr.x, tr.y + 5.0, tr.w, 5.0), 2.5, (0.5, 0.5, 0.55, 0.55));
        d.retangulo(Retangulo::novo(tr.x, tr.y + 5.0, tr.w * frac.clamp(0.0, 1.0), 5.0), 2.5, d.paleta.acento);
        d.circulo(tr.x + tr.w * frac.clamp(0.0, 1.0), tr.y + 7.5, 8.0, (1.0, 1.0, 1.0, 1.0));
        self.hits.push((tr, Acao::Slider(s)));
        *y += 68.0;
    }
    fn botao(&mut self, d: &mut Desenho, x: f32, y: f32, w: f32, rotulo: &str, acao: Acao, destaque: bool) {
        let r = Retangulo::novo(x, y, w, 36.0);
        if destaque {
            d.retangulo(r, 10.0, d.paleta.acento);
            d.texto_linha(rotulo, r.x, r.y + 18.0, r.w, 13.5, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        } else {
            d.vidro(r, 10.0);
            d.texto_linha(rotulo, r.x, r.y + 18.0, r.w, 13.5, true, d.paleta.texto, Alinhar::Centro);
        }
        self.hits.push((r, acao));
    }

    fn pagina_aparencia(&mut self, d: &mut Desenho, cx: f32, cw: f32) {
        let mut y = self.titulo_pagina(d, cx, "Aparência");
        d.texto_linha("Tema", cx, y + 8.0, 300.0, 13.0, true, d.paleta.texto_dim, Alinhar::Esquerda);
        y += 26.0;
        // five theme cards
        let temas = Tema::todos();
        let card_w = (cw - 4.0 * 10.0) / 5.0;
        for (i, t) in temas.iter().enumerate() {
            let pal = t.paleta(self.ajustes.escuro);
            let r = Retangulo::novo(cx + (i as f32) * (card_w + 10.0), y, card_w, 92.0);
            // swatch: glass mini
            let sw = Retangulo::novo(r.x, r.y, r.w, 58.0);
            let pal2 = larpmac_comum::tema::Paleta { vidro: pal.vidro, ..pal };
            let _ = pal2;
            desenho::desenhar_vidro(d.rt, sw, 12.0, &pal, self.ajustes.vidro_contorno, None, None, self.ajustes.escuro);
            desenho::desenhar_texto_linha(d.rt, &t.nome(), r.x, r.y + 74.0, r.w, 12.0 * 1.0, self.ajustes.tema == *t, d.paleta.texto, Alinhar::Centro);
            if self.ajustes.tema == *t {
                desenho::desenhar_circulo(d.rt, r.x + r.w / 2.0, r.y + 88.0, 3.0, d.paleta.acento);
            }
            self.hits.push((r, Acao::Tema(*t)));
        }
        y += 104.0;
        self.toggle(d, cx, cw, &mut y, "Modo Escuro", "", Alt::Escuro);
        self.toggle(d, cx, cw, &mut y, "Vidro Real (captura ao vivo)", "Refrata o conteúdo real atrás dos painéis", Alt::VidroReal);
        self.toggle(d, cx, cw, &mut y, "Reduzir Transparência", "", Alt::ReduzirTransp);
        self.toggle(d, cx, cw, &mut y, "Liquid Glass Tingido", "Tinge o vidro com a cor de destaque do tema", Alt::Tingido);
        let cont = (self.ajustes.vidro_contorno * 100.0).round() as i32;
        self.slider(d, cx, cw, &mut y, "Contorno especular", format!("{cont}%"), self.ajustes.vidro_contorno / 2.0, Slider::Contorno);
        let refr = (self.ajustes.refracao * 100.0).round() as i32;
        self.slider(d, cx, cw, &mut y, "Refração da lente", format!("{refr}%"), self.ajustes.refracao, Slider::Refracao);
    }

    fn pagina_dock(&mut self, d: &mut Desenho, cx: f32, cw: f32) {
        let mut y = self.titulo_pagina(d, cx, "Mesa e Dock");
        self.toggle(d, cx, cw, &mut y, "Ampliação do Dock", "Ícones crescem perto do ponteiro", Alt::DockMagnificar);
        self.toggle(d, cx, cw, &mut y, "Ocultar automaticamente", "O Dock aparece ao encostar na base da tela", Alt::DockAutohide);
        let tam = (self.ajustes.dock_tamanho * 100.0).round() as i32;
        self.slider(d, cx, cw, &mut y, "Tamanho do Dock", format!("{tam}%"), (self.ajustes.dock_tamanho - 0.5) / 1.1, Slider::DockTamanho);
        self.toggle(d, cx, cw, &mut y, "Segundos no relógio", "", Alt::RelogioSegundos);
        y += 6.0;
        d.texto_linha("Clique com o botão direito num ícone do Dock para fixar/desafixar. Para voltar aos padrões:", cx, y + 10.0, cw, 12.0, false, d.paleta.texto_dim, Alinhar::Esquerda);
        y += 30.0;
        self.botao(d, cx, y, 240.0, "Restaurar Dock padrão", Acao::LimparDock, false);
    }

    fn pagina_sistema(&mut self, d: &mut Desenho, cx: f32, cw: f32) {
        let mut y = self.titulo_pagina(d, cx, "Sistema");
        self.toggle(d, cx, cw, &mut y, "Barras de título do macOS", "Em todos os aplicativos (via gancho)", Alt::TitulosMac);
        self.toggle(d, cx, cw, &mut y, "Esconder telas do Windows", "Barra de tarefas, Game Bar, Copilot…", Alt::EsconderTelas);
        self.toggle(d, cx, cw, &mut y, "Avisos de erro no estilo Mac", "“X fechou inesperadamente.”", Alt::CrashMac);
        self.toggle(d, cx, cw, &mut y, "Finder como padrão", "Pastas abrem no LarpMacFinder", Alt::FinderPadrao);
        self.toggle(d, cx, cw, &mut y, "Redirecionar Ajustes do Windows", "ms-settings: abre o LarpMac", Alt::RedirecionarMs);
        self.toggle(d, cx, cw, &mut y, "Substituir o shell no logon", "Avançado: o Explorer não inicia (backup guardado)", Alt::SubstituirShell);
        y += 8.0;
        self.botao(d, cx, y, 280.0, "Devolver o Windows como estava", Acao::RestaurarWindows, false);
    }

    fn pagina_sobre(&mut self, d: &mut Desenho, cx: f32, cw: f32) {
        let mut y = self.titulo_pagina(d, cx, "Sobre o LarpMac");
        d.vidro(Retangulo::novo(cx, y, cw, 120.0), 16.0);
        d.texto_linha("LarpMac 1.0.0", cx + 18.0, y + 30.0, cw - 36.0, 20.0, true, d.paleta.texto, Alinhar::Esquerda);
        d.texto_linha("Um ambiente de área de trabalho estilo macOS", cx + 18.0, y + 56.0, cw - 36.0, 13.0, false, d.paleta.texto, Alinhar::Esquerda);
        d.texto_linha("rodando nativamente sobre o Windows 11 — Liquid Glass", cx + 18.0, y + 76.0, cw - 36.0, 13.0, false, d.paleta.texto_dim, Alinhar::Esquerda);
        d.texto_linha("com DirectComposition/Direct2D, temas Tahoe e Golden Gate.", cx + 18.0, y + 94.0, cw - 36.0, 13.0, false, d.paleta.texto_dim, Alinhar::Esquerda);
        y += 140.0;
        d.texto_linha("Instalado em:", cx, y + 10.0, 120.0, 12.5, true, d.paleta.texto_dim, Alinhar::Esquerda);
        d.texto_linha(&dir_do_exe().to_string_lossy(), cx + 124.0, y + 10.0, cw - 124.0, 12.5, false, d.paleta.texto, Alinhar::Esquerda);
        y += 34.0;
        self.botao(d, cx, y, 240.0, "Desinstalar o LarpMac…", Acao::Desinstalar, false);
    }
}

fn restaurar_windows() {
    let mut aj = Ajustes::carregar();
    let _ = registro::aplicar(&mut aj, &registro::lista_esconder(), false);
    let _ = registro::aplicar(&mut aj, &registro::lista_crash(), false);
    registro::restaurar_finder_padrao(&dir_dados());
    registro::restaurar_shell_winlogon(&mut aj);
    registro::restaurar_ms_settings();
    aj.esconder_telas_windows = false;
    aj.crash_mac = false;
    aj.finder_padrao = false;
    aj.substituir_shell = false;
    aj.redirecionar_ms_settings = false;
    let _ = aj.salvar();
    registro::avisar_windows();
    // bring Explorer chrome back now
    let _ = std::process::Command::new("explorer.exe").spawn();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            windows::core::PCWSTR("O Windows foi restaurado ao estado anterior.\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            windows::core::PCWSTR("LarpMac\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MB_OK | windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
        );
    }
}

fn desinstalar() {
    let setup = dir_do_exe().join(nomes::SETUP_EXE);
    let _ = std::process::Command::new(&setup).arg("--desinstalar").spawn();
}

fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let args: Vec<String> = std::env::args().collect();
    let sobre = args.iter().any(|a| a == "--sobre");
    let app = App::novo(sobre);
    std::process::exit(rodar("Ajustes do Sistema", "LarpMacSettings", 880.0, 600.0, app));
}
