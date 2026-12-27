#![windows_subsystem = "windows"]
//! Forçar Saída — the macOS ⌘⌥Esc sheet: pick an app window and force-quit
//! its process (or just close the window).

use std::collections::HashMap;

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};
use larpmac_comum::win::processos::{self, JanelaInfo};

struct App {
    janelas: Vec<JanelaInfo>,
    sel: Option<usize>,
    botoes: Vec<(Retangulo, String)>,
    nomes: HashMap<u32, String>,
}

fn nome_amigavel(exe: &str) -> String {
    let stem = std::path::Path::new(exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let low = stem.to_ascii_lowercase();
    match low.as_str() {
        "larpmacfinder" => "Finder".into(),
        "larpmacsettings" => "Ajustes do Sistema".into(),
        "larpmacterminal" => "Terminal".into(),
        other => stem.clone().replace("LarpMac", ""),
    }.replace("larpmac", "LarpMac")
}

impl App {
    fn novo() -> App {
        let mut a = App { janelas: Vec::new(), sel: None, botoes: Vec::new(), nomes: HashMap::new() };
        a.atualizar();
        a
    }
    fn atualizar(&mut self) {
        let meu_pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
        self.janelas = processos::janelas_topo().into_iter().filter(|j| j.pid != meu_pid).collect();
        for j in &self.janelas {
            self.nomes.entry(j.pid).or_insert_with(|| nome_amigavel(&j.exe));
        }
        if let Some(s) = self.sel {
            if s >= self.janelas.len() {
                self.sel = None;
            }
        }
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        d.texto_linha("Forçar Saída de Aplicativos", 20.0, 28.0, 500.0, 18.0, true, pal.texto, Alinhar::Esquerda);
        d.texto_linha("Se um aplicativo não responder, selecione-o e clique em Forçar Saída.", 20.0, 52.0, w - 40.0, 12.5, false, pal.texto_dim, Alinhar::Esquerda);
        let mut y = 76.0;
        for (i, j) in self.janelas.iter().enumerate() {
            let r = Retangulo::novo(16.0, y, w - 32.0, 34.0);
            if self.sel == Some(i) {
                d.vidro(r, 9.0);
            }
            let nome = self.nomes.get(&j.pid).cloned().unwrap_or_else(|| "Aplicativo".into());
            d.texto_linha(&nome, r.x + 14.0, r.y + 17.0, 200.0, 13.5, self.sel == Some(i), pal.texto, Alinhar::Esquerda);
            d.texto_linha(&j.titulo, r.x + 220.0, r.y + 17.0, r.w - 236.0, 12.0, false, pal.texto_dim, Alinhar::Esquerda);
            self.botoes.push((r, format!("sel:{i}")));
            y += 38.0;
            if y > h - 90.0 {
                break;
            }
        }
        if self.janelas.is_empty() {
            d.texto_linha("Nenhuma janela de aplicativo aberta.", 20.0, y + 16.0, w - 40.0, 13.0, false, pal.texto_dim, Alinhar::Esquerda);
        }
        let fechar = Retangulo::novo(w - 300.0, h - 56.0, 140.0, 38.0);
        d.vidro(fechar, 11.0);
        d.texto_linha("Fechar janela", fechar.x, fechar.y + 19.0, fechar.w, 13.0, true, pal.texto, Alinhar::Centro);
        self.botoes.push((fechar, "fechar".into()));
        let forcar = Retangulo::novo(w - 150.0, h - 56.0, 140.0, 38.0);
        let ativo = self.sel.is_some();
        if ativo {
            d.retangulo(forcar, 11.0, (0.92, 0.30, 0.25, 1.0));
            d.texto_linha("Forçar Saída", forcar.x, forcar.y + 19.0, forcar.w, 13.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        } else {
            d.vidro(forcar, 11.0);
            d.texto_linha("Forçar Saída", forcar.x, forcar.y + 19.0, forcar.w, 13.0, true, pal.texto_dim, Alinhar::Centro);
        }
        self.botoes.push((forcar, "forcar".into()));
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "fechar" => {
                        if let Some(i) = self.sel {
                            if let Some(j) = self.janelas.get(i) {
                                processos::fechar_janela(j.hwnd);
                            }
                        }
                    }
                    "forcar" => {
                        if let Some(i) = self.sel {
                            if let Some(j) = self.janelas.get(i) {
                                let _ = processos::encerrar_pid(j.pid);
                            }
                        }
                        self.sel = None;
                    }
                    _ => {
                        if let Some(i) = a.strip_prefix("sel:").and_then(|s| s.parse::<usize>().ok()) {
                            self.sel = Some(i);
                        }
                    }
                }
                self.atualizar();
                return;
            }
        }
    }
    fn temporizador(&mut self) {
        self.atualizar();
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn main() {
    std::process::exit(rodar("Forçar Saída", "LarpMacForceQuit", 640.0, 460.0, App::novo()));
}
