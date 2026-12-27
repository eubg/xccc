#![windows_subsystem = "windows"]
//! Música — plays the real Music folder through WinMM MCI
//! (mciSendString), with play / pause / stop and next-previous.

use std::path::{Path, PathBuf};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

fn pasta_musica() -> PathBuf {
    let user = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    Path::new(&user).join("Music")
}

fn listar() -> Vec<PathBuf> {
    let mut v = Vec::new();
    fn varrer(dir: &Path, out: &mut Vec<PathBuf>, prof: u32) {
        if prof == 0 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                varrer(&p, out, prof - 1);
            } else {
                let ext = p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                if matches!(ext.as_str(), "mp3" | "wav" | "wma" | "flac" | "m4a" | "ogg" | "aac") {
                    out.push(p);
                }
            }
        }
    }
    varrer(&pasta_musica(), &mut v, 3);
    v.sort();
    v
}

fn mci(cmd: &str) -> bool {
    // mciSendStringW from winmm.dll
    let c: Vec<u16> = cmd.encode_utf16().chain([0]).collect();
    let mut ret = [0u16; 256];
    unsafe {
        let r = mci_send_string(c.as_ptr(), ret.as_mut_ptr(), 256);
        r == 0
    }
}

#[link(name = "winmm")]
extern "system" {
    #[link_name = "mciSendStringW"]
    fn mci_send_string(comando: *const u16, retorno: *mut u16, tam: u32) -> u32;
}

struct App {
    faixas: Vec<PathBuf>,
    sel: Option<usize>,
    tocando: Option<usize>,
    pausado: bool,
    botoes: Vec<(Retangulo, String)>,
    linhas: Vec<(Retangulo, usize)>,
}

impl App {
    fn novo() -> App {
        App { faixas: listar(), sel: None, tocando: None, pausado: false, botoes: Vec::new(), linhas: Vec::new() }
    }
    fn tocar(&mut self, i: usize) {
        let Some(p) = self.faixas.get(i) else { return };
        let _ = mci("stop larpmacmusica");
        let _ = mci("close larpmacmusica");
        let cmd = format!("open \"{}\" alias larpmacmusica", p.to_string_lossy());
        if mci(&cmd) {
            let _ = mci("play larpmacmusica");
            self.tocando = Some(i);
            self.pausado = false;
        }
    }
    fn parar(&mut self) {
        let _ = mci("stop larpmacmusica");
        let _ = mci("close larpmacmusica");
        self.tocando = None;
        self.pausado = false;
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        self.linhas.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        // header art
        d.texto_linha("Biblioteca", 20.0, 30.0, 300.0, 20.0, true, pal.texto, Alinhar::Esquerda);
        d.texto_linha(&format!("{} músicas", self.faixas.len()), 20.0, 56.0, 300.0, 12.5, false, pal.texto_dim, Alinhar::Esquerda);
        let mut y = 84.0;
        if self.faixas.is_empty() {
            d.texto_linha("Nenhuma música encontrada na pasta Música.", 20.0, y + 20.0, w - 40.0, 13.5, false, pal.texto_dim, Alinhar::Esquerda);
        }
        for (i, p) in self.faixas.iter().enumerate() {
            if y > h - 120.0 {
                break;
            }
            let r = Retangulo::novo(14.0, y, w - 28.0, 44.0);
            let ativo = self.tocando == Some(i);
            if self.sel == Some(i) || ativo {
                d.vidro(r, 10.0);
            }
            let nome = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let artista = p.parent().and_then(|x| x.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if ativo {
                d.texto_linha(if self.pausado { "⏸" } else { "▶" }, r.x + 20.0, r.y + 22.0, 24.0, 14.0, false, pal.acento, Alinhar::Centro);
            }
            d.texto_linha(&nome, r.x + 52.0, r.y + 18.0, r.w - 70.0, 14.0, ativo || self.sel == Some(i), pal.texto, Alinhar::Esquerda);
            if !artista.is_empty() {
                d.texto_linha(&artista, r.x + 52.0, r.y + 35.0, r.w - 70.0, 11.5, false, pal.texto_dim, Alinhar::Esquerda);
            }
            self.linhas.push((r, i));
            y += 48.0;
        }
        // player bar (bottom)
        let bar = Retangulo::novo(0.0, h - 84.0, w, 84.0);
        d.vidro(bar, 0.0);
        let atual = self.tocando.and_then(|i| self.faixas.get(i)).map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
        d.texto_linha(atual.as_deref().unwrap_or("Nada tocando"), 18.0, h - 58.0, 320.0, 13.5, true, pal.texto, Alinhar::Esquerda);
        let base_x = w / 2.0 - 120.0;
        for (i, (rot, acao)) in [("⏮", "ant"), ("▶❚❚", "playpause"), ("⏭", "prox"), ("⏹", "stop")].iter().enumerate() {
            let r = Retangulo::novo(base_x + (i as f32) * 62.0, h - 66.0, 54.0, 40.0);
            d.vidro(r, 10.0);
            d.texto_linha(rot, r.x, r.y + 20.0, r.w, 14.0, true, pal.texto, Alinhar::Centro);
            self.botoes.push((r, acao.to_string()));
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "ant" => {
                        if let Some(i) = self.tocando {
                            if i > 0 {
                                self.tocar(i - 1);
                            }
                        }
                    }
                    "prox" => {
                        if let Some(i) = self.tocando {
                            if i + 1 < self.faixas.len() {
                                self.tocar(i + 1);
                            }
                        }
                    }
                    "playpause" => {
                        if self.tocando.is_some() {
                            if self.pausado {
                                let _ = mci("resume larpmacmusica");
                                self.pausado = false;
                            } else {
                                let _ = mci("pause larpmacmusica");
                                self.pausado = true;
                            }
                        } else if let Some(i) = self.sel {
                            self.tocar(i);
                        }
                    }
                    "stop" => self.parar(),
                    _ => {}
                }
                return;
            }
        }
        for (r, i) in self.linhas.clone() {
            if r.contem(x, y) {
                self.sel = Some(i);
                return;
            }
        }
    }
    fn clique_direito(&mut self, x: f32, y: f32) {
        for (r, i) in self.linhas.clone() {
            if r.contem(x, y) {
                self.tocar(i);
                self.sel = Some(i);
                return;
            }
        }
    }
    fn temporizador(&mut self) {
        // verificar fim da faixa via MCI status
        if self.tocando.is_some() && !self.pausado {
            let mut ret = [0u16; 64];
            let c: Vec<u16> = "status larpmacmusica mode".encode_utf16().chain([0]).collect();
            unsafe {
                let _ = mci_send_string(c.as_ptr(), ret.as_mut_ptr(), 64);
            }
            let s = String::from_utf16_lossy(&ret);
            if s.trim_end_matches('\0').trim() == "stopped" {
                if let Some(i) = self.tocando {
                    if i + 1 < self.faixas.len() {
                        self.tocar(i + 1);
                    } else {
                        self.tocando = None;
                    }
                }
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = mci("stop larpmacmusica");
        let _ = mci("close larpmacmusica");
    }
}

fn main() {
    std::process::exit(rodar("Música", "LarpMacMusic", 820.0, 580.0, App::novo()));
}
