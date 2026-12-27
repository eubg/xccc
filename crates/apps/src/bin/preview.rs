#![windows_subsystem = "windows"]
//! Preview — image viewer (rotate by pixels, zoom), text preview and a
//! graceful PDF hand-off to the system viewer.

use std::path::{Path, PathBuf};

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

struct App {
    caminho: Option<PathBuf>,
    pixels: Option<(u32, u32, Vec<u8>)>,
    rotacao: u32, // 0,90,180,270 (pixel rotation)
    zoom: f32,
    botoes: Vec<(Retangulo, String)>,
    texto: Option<String>,
    erro: String,
    aguardando: Option<PathBuf>,
}

fn girar_pxs(w: u32, h: u32, px: &[u8], graus: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (w as usize, h as usize);
    match graus % 360 {
        90 => {
            let mut out = vec![0u8; px.len()];
            for y in 0..h {
                for x in 0..w {
                    let src = (y * w + x) * 4;
                    let nx = h - 1 - y;
                    let ny = x;
                    let dst = (ny * h + nx) * 4;
                    out[dst..dst + 4].copy_from_slice(&px[src..src + 4]);
                }
            }
            (h as u32, w as u32, out)
        }
        180 => {
            let mut out = vec![0u8; px.len()];
            for y in 0..h {
                for x in 0..w {
                    let src = (y * w + x) * 4;
                    let dst = ((h - 1 - y) * w + (w - 1 - x)) * 4;
                    out[dst..dst + 4].copy_from_slice(&px[src..src + 4]);
                }
            }
            (w as u32, h as u32, out)
        }
        270 => {
            let mut out = vec![0u8; px.len()];
            for y in 0..h {
                for x in 0..w {
                    let src = (y * w + x) * 4;
                    let nx = y;
                    let ny = w - 1 - x;
                    let dst = (ny * h + nx) * 4;
                    out[dst..dst + 4].copy_from_slice(&px[src..src + 4]);
                }
            }
            (h as u32, w as u32, out)
        }
        _ => (w as u32, h as u32, px.to_vec()),
    }
}

impl App {
    fn novo(caminho: Option<PathBuf>) -> App {
        let mut a = App { caminho: None, pixels: None, rotacao: 0, zoom: 1.0, botoes: Vec::new(), texto: None, erro: String::new(), aguardando: None };
        if let Some(c) = caminho {
            a.abrir(&c);
        }
        a
    }
    fn abrir(&mut self, caminho: &Path) {
        self.caminho = Some(caminho.to_path_buf());
        self.rotacao = 0;
        self.zoom = 1.0;
        self.erro.clear();
        let ext = caminho.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if ext == "pdf" {
            self.pixels = None;
            self.texto = None;
            self.erro = "pdf".into();
            return;
        }
        if larpmac_comum::win::imagem::eh_imagem(caminho) {
            self.pixels = larpmac_comum::win::imagem::decodificar_pixels_limitado(caminho, 4000);
            self.texto = None;
            if self.pixels.is_none() {
                self.erro = "Não foi possível ler esta imagem.".into();
            }
        } else {
            match std::fs::read(caminho) {
                Ok(b) => {
                    self.texto = Some(String::from_utf8_lossy(&b[..b.len().min(200_000)]).into_owned());
                    self.pixels = None;
                }
                Err(_) => self.erro = "Não foi possível abrir o arquivo.".into(),
            }
        }
    }
    fn abrir_picker(&mut self) {
        let mut buf = vec![0u16; 1024];
        let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
        buf.truncate(n as usize);
        let pasta = PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let finder = pasta.join(nomes::FINDER_EXE);
        let resultado = std::env::temp_dir().join("larpmac_preview_abrir.txt");
        let _ = std::fs::remove_file(&resultado);
        self.aguardando = Some(resultado.clone());
        let ini = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        let _ = std::process::Command::new(&finder)
            .arg("--escolher=open")
            .arg(format!("--inicial={ini}"))
            .env("LARPMAC_FINDER_RESULT", &resultado)
            .spawn();
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        let nome = self.caminho.as_ref().map(|c| c.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).unwrap_or_else(|| "Preview".into());
        d.texto_linha(&nome, 16.0, 24.0, 400.0, 15.0, true, pal.texto, Alinhar::Esquerda);
        // toolbar buttons
        let mut bx = w - 470.0;
        for (rot, acao) in [("−", "menos"), ("+", "mais"), ("Girar", "girar"), ("Abrir…", "abrir"), ("Sistema", "sistema")] {
            let bw = if rot.len() > 1 { 86.0 } else { 40.0 };
            let r = Retangulo::novo(bx, 8.0, bw, 32.0);
            d.vidro(r, 9.0);
            d.texto_linha(rot, r.x, r.y + 16.0, r.w, 13.0, true, pal.texto, Alinhar::Centro);
            self.botoes.push((r, acao.into()));
            bx += bw + 8.0;
        }
        let area = Retangulo::novo(16.0, 52.0, w - 32.0, h - 68.0);
        if self.erro == "pdf" {
            d.texto_linha("Este é um documento PDF.", area.x, area.y + 80.0, area.w, 16.0, true, pal.texto, Alinhar::Centro);
            d.texto_linha("Abra-o no visualizador padrão do Windows (botão “Sistema”).", area.x, area.y + 110.0, area.w, 13.0, false, pal.texto_dim, Alinhar::Centro);
        } else if !self.erro.is_empty() {
            d.texto_linha(&self.erro, area.x, area.y + 80.0, area.w, 14.0, false, (0.92, 0.30, 0.25, 1.0), Alinhar::Centro);
            d.texto_linha("Use “Abrir…” para escolher uma imagem ou texto.", area.x, area.y + 110.0, area.w, 13.0, false, pal.texto_dim, Alinhar::Centro);
        } else if let Some((iw0, ih0, px)) = &self.pixels {
            let (iw, ih, px2) = girar_pxs(*iw0, *ih0, px, self.rotacao);
            if let Some(bmp) = larpmac_comum::win::imagem::bitmap_de_pixels(&*d.rt, iw, ih, &px2) {
                let esc_fit = ((area.w) / iw as f32).min((area.h) / ih as f32);
                let esc = esc_fit * self.zoom;
                let dw = iw as f32 * esc;
                let dh = ih as f32 * esc;
                let dest = Retangulo::novo(area.x + (area.w - dw) / 2.0, area.y + (area.h - dh) / 2.0, dw, dh);
                unsafe {
                    let _ = d.rt.DrawBitmap(&bmp, Some(&larpmac_comum::win::desenho::rect_d2d(dest)), 1.0, larpmac_comum::win::desenho::interp_linear(), None);
                }
            }
        } else if let Some(t) = &self.texto {
            d.texto(t, area, 13.0, false, pal.texto, Alinhar::Esquerda);
        } else {
            d.texto_linha("Nenhum arquivo aberto. Clique em “Abrir…” ou arraste um caminho pela linha de comando.", area.x, area.y + 60.0, area.w, 13.5, false, pal.texto_dim, Alinhar::Centro);
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "menos" => self.zoom = (self.zoom * 0.8).max(0.1),
                    "mais" => self.zoom = (self.zoom * 1.25).min(8.0),
                    "girar" => self.rotacao = (self.rotacao + 90) % 360,
                    "abrir" => self.abrir_picker(),
                    "sistema" => {
                        if let Some(c) = &self.caminho {
                            let wide: Vec<u16> = c.to_string_lossy().encode_utf16().chain([0]).collect();
                            unsafe {
                                let _ = windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::PCWSTR::from_raw("open\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()), windows::core::PCWSTR(wide.as_ptr()), windows::core::PCWSTR::null(), windows::core::PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
        }
    }
    fn temporizador(&mut self) {
        if let Some(arq) = self.aguardando.clone() {
            if arq.exists() {
                if let Ok(txt) = std::fs::read_to_string(&arq) {
                    let p = txt.trim();
                    if !p.is_empty() {
                        self.abrir(Path::new(p));
                    }
                }
                let _ = std::fs::remove_file(&arq);
                self.aguardando = None;
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn main() {
    let arg = std::env::args().nth(1).map(PathBuf::from);
    std::process::exit(rodar("Preview", "LarpMacPreview", 920.0, 620.0, App::novo(arg)));
}
