#![windows_subsystem = "windows"]
//! Fotos — browses the real Pictures folder with WIC thumbnails; viewer,
//! trash and "open in Preview". Import uses the Finder picker contract.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

fn dir_imagens() -> PathBuf {
    let user = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    Path::new(&user).join("Pictures")
}
fn dir_do_exe() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

fn listar_fotos() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let base = dir_imagens();
    fn varrer(dir: &Path, out: &mut Vec<PathBuf>, prof: u32) {
        if prof == 0 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                varrer(&p, out, prof - 1);
            } else if larpmac_comum::win::imagem::eh_imagem(&p) {
                out.push(p);
            }
        }
    }
    varrer(&base, &mut v, 3);
    v.sort();
    v
}

struct App {
    fotos: Vec<PathBuf>,
    sel: Option<usize>,
    vendo: Option<usize>,
    cache: HashMap<String, Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>>,
    botoes: Vec<(Retangulo, String)>,
    grade: Vec<(Retangulo, usize)>,
    aguardando_import: Option<PathBuf>,
    mensagem: String,
}

impl App {
    fn novo() -> App {
        App { fotos: listar_fotos(), sel: None, vendo: None, cache: HashMap::new(), botoes: Vec::new(), grade: Vec::new(), aguardando_import: None, mensagem: String::new() }
    }
    fn thumb(&mut self, rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, caminho: &Path) -> Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap> {
        let chave = caminho.to_string_lossy().into_owned();
        if let Some(v) = self.cache.get(&chave) {
            return v.clone();
        }
        let bmp = larpmac_comum::win::imagem::decodificar_pixels_limitado(caminho, 320)
            .and_then(|(w, h, px)| larpmac_comum::win::imagem::bitmap_de_pixels(rt, w, h, &px));
        if self.cache.len() > 200 {
            self.cache.clear();
        }
        self.cache.insert(chave, bmp.clone());
        bmp
    }
    fn importar(&mut self) {
        let bin = dir_do_exe();
        let finder = bin.join(nomes::FINDER_EXE);
        if !finder.is_file() {
            self.mensagem = "Finder não encontrado.".into();
            return;
        }
        let resultado = std::env::temp_dir().join("larpmac_fotos_import.txt");
        let _ = std::fs::remove_file(&resultado);
        self.aguardando_import = Some(resultado.clone());
        let ini = dir_imagens();
        let _ = std::process::Command::new(&finder)
            .arg("--escolher=open")
            .arg(format!("--inicial={}", ini.to_string_lossy()))
            .env("LARPMAC_FINDER_RESULT", &resultado)
            .spawn();
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        self.grade.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        if let Some(idx) = self.vendo {
            // viewer
            let voltar = Retangulo::novo(14.0, 10.0, 110.0, 32.0);
            d.vidro(voltar, 9.0);
            d.texto_linha("‹ Fotos", voltar.x, voltar.y + 16.0, voltar.w, 13.0, true, pal.texto, Alinhar::Centro);
            self.botoes.push((voltar, "voltar".into()));
            if let Some(caminho) = self.fotos.get(idx).cloned() {
                if let Some((iw, ih, px)) = larpmac_comum::win::imagem::decodificar_pixels_limitado(&caminho, 1600) {
                    if let Some(bmp) = larpmac_comum::win::imagem::bitmap_de_pixels(&*d.rt, iw, ih, &px) {
                        let area = Retangulo::novo(20.0, 52.0, w - 40.0, h - 130.0);
                        let esc = (area.w / iw as f32).min(area.h / ih as f32);
                        let dw = iw as f32 * esc;
                        let dh = ih as f32 * esc;
                        let dest = Retangulo::novo(area.x + (area.w - dw) / 2.0, area.y + (area.h - dh) / 2.0, dw, dh);
                        unsafe {
                            let _ = d.rt.DrawBitmap(&bmp, Some(&larpmac_comum::win::desenho::rect_d2d(dest)), 1.0, larpmac_comum::win::desenho::interp_linear(), None);
                        }
                    }
                }
                let nome = caminho.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                d.texto_linha(&nome, 0.0, h - 62.0, w, 14.0, true, pal.texto, Alinhar::Centro);
                let apagar = Retangulo::novo(w - 250.0, h - 44.0, 110.0, 34.0);
                d.vidro(apagar, 10.0);
                d.texto_linha("Apagar", apagar.x, apagar.y + 17.0, apagar.w, 12.5, true, (0.92, 0.30, 0.25, 1.0), Alinhar::Centro);
                self.botoes.push((apagar, "apagar".into()));
                let abrir = Retangulo::novo(w - 136.0, h - 44.0, 120.0, 34.0);
                d.vidro(abrir, 10.0);
                d.texto_linha("Abrir no Preview", abrir.x, abrir.y + 17.0, abrir.w, 12.5, true, pal.texto, Alinhar::Centro);
                self.botoes.push((abrir, "preview".into()));
            }
            return;
        }
        // toolbar
        d.texto_linha("Fotos", 18.0, 26.0, 300.0, 19.0, true, pal.texto, Alinhar::Esquerda);
        let imp = Retangulo::novo(w - 150.0, 10.0, 132.0, 34.0);
        d.retangulo(imp, 10.0, pal.acento);
        d.texto_linha("Importar…", imp.x, imp.y + 17.0, imp.w, 13.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        self.botoes.push((imp, "importar".into()));
        if !self.mensagem.is_empty() {
            d.texto_linha(&self.mensagem, 18.0, 52.0, w - 36.0, 12.0, false, pal.acento, Alinhar::Esquerda);
        }
        if self.fotos.is_empty() {
            d.texto_linha("Nenhuma foto em Imagens ainda. Use Importar para trazer fotos.", 18.0, 100.0, w - 36.0, 13.5, false, pal.texto_dim, Alinhar::Esquerda);
            return;
        }
        let cell = 140.0;
        let cols = ((w - 24.0) / cell) as usize;
        let cols = cols.max(1);
        let mut rt_bmp: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap> = None;
        let _ = &mut rt_bmp;
        for (i, caminho) in self.fotos.clone().iter().enumerate() {
            let col = (i % cols) as f32;
            let row = (i / cols) as f32;
            let r = Retangulo::novo(12.0 + col * cell, 64.0 + row * (cell + 6.0), cell - 10.0, cell - 10.0);
            if self.sel == Some(i) {
                d.vidro(r, 10.0);
            }
            if let Some(bmp) = self.thumb(&*d.rt, caminho) {
                let sz = unsafe { bmp.GetSize() };
                let esc = ((r.w - 10.0) / sz.width).min((r.h - 10.0) / sz.height).min(1.0);
                let dw = sz.width * esc;
                let dh = sz.height * esc;
                let dest = Retangulo::novo(r.x + (r.w - dw) / 2.0, r.y + (r.h - dh) / 2.0, dw, dh);
                unsafe {
                    let _ = d.rt.DrawBitmap(&bmp, Some(&larpmac_comum::win::desenho::rect_d2d(dest)), 1.0, larpmac_comum::win::desenho::interp_linear(), None);
                }
            }
            self.grade.push((r, i));
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "voltar" => self.vendo = None,
                    "importar" => self.importar(),
                    "apagar" => {
                        if let Some(idx) = self.vendo {
                            if let Some(c) = self.fotos.get(idx) {
                                mover_lixeira(c);
                            }
                            self.fotos = listar_fotos();
                            self.vendo = None;
                            self.cache.clear();
                        }
                    }
                    "preview" => {
                        if let Some(idx) = self.vendo {
                            if let Some(c) = self.fotos.get(idx) {
                                let exe = dir_do_exe().join(nomes::PREVIEW_EXE);
                                let _ = std::process::Command::new(exe).arg(c).spawn();
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
        }
        for (r, i) in self.grade.clone() {
            if r.contem(x, y) {
                self.sel = Some(i);
                self.vendo = Some(i);
                return;
            }
        }
    }
    fn temporizador(&mut self) {
        if let Some(arq) = self.aguardando_import.clone() {
            if arq.exists() {
                if let Ok(txt) = std::fs::read_to_string(&arq) {
                    let origem = txt.trim();
                    if !origem.is_empty() {
                        let src = Path::new(origem);
                        if src.is_file() {
                            if let Some(nome) = src.file_name() {
                                let destino = dir_imagens().join(nome);
                                if std::fs::copy(src, &destino).is_ok() {
                                    self.mensagem = format!("Importada: {}", destino.display());
                                    self.fotos = listar_fotos();
                                    self.cache.clear();
                                }
                            }
                        }
                    }
                }
                let _ = std::fs::remove_file(&arq);
                self.aguardando_import = None;
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn mover_lixeira(caminho: &Path) {
    use windows::Win32::UI::Shell::{SHFileOperationW, SHFILEOPSTRUCTW};
    let de: Vec<u16> = caminho.to_string_lossy().encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW::default();
    op.wFunc = 3;
    op.pFrom = windows::core::PCWSTR(de.as_ptr());
    op.fFlags = (0x40 | 0x10 | 0x400) as u16;
    unsafe {
        let _ = SHFileOperationW(&mut op);
    }
}

fn main() {
    std::process::exit(rodar("Fotos", "LarpMacPhotos", 900.0, 600.0, App::novo()));
}
