#![windows_subsystem = "windows"]
//! TextEdit — rich-text-feel plain editor: open/save (via the Finder picker
//! contract for Save-As), zoomable type, word count, print via shell.

use std::path::{Path, PathBuf};

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

struct App {
    caminho: Option<PathBuf>,
    linhas: Vec<String>,
    caret_linha: usize,
    caret_col: usize,
    zoom: f32, // text zoom 0.8..2
    scroll: i32,
    botoes: Vec<(Retangulo, String)>,
    mensagem: String,
    aguardando_salvar: Option<PathBuf>,
    aguardando_abrir: Option<PathBuf>,
}

impl App {
    fn novo(caminho: Option<PathBuf>) -> App {
        let mut a = App { caminho: None, linhas: vec![String::new()], caret_linha: 0, caret_col: 0, zoom: 1.0, scroll: 0, botoes: Vec::new(), mensagem: String::new(), aguardando_salvar: None, aguardando_abrir: None };
        if let Some(c) = caminho {
            a.abrir(&c);
        }
        a
    }
    fn abrir(&mut self, caminho: &Path) {
        match std::fs::read(caminho) {
            Ok(b) => {
                let t = String::from_utf8_lossy(&b).into_owned();
                self.linhas = if t.is_empty() { vec![String::new()] } else { t.lines().map(|s| s.to_string()).collect() };
                if self.linhas.is_empty() {
                    self.linhas.push(String::new());
                }
                self.caminho = Some(caminho.to_path_buf());
                self.caret_linha = 0;
                self.caret_col = 0;
                self.scroll = 0;
                self.mensagem.clear();
            }
            Err(_) => self.mensagem = "Não foi possível abrir o arquivo.".into(),
        }
    }
    fn salvar_direto(&mut self) -> bool {
        if let Some(c) = &self.caminho {
            let texto = self.linhas.join("\r\n");
            match std::fs::write(c, texto) {
                Ok(_) => {
                    self.mensagem = format!("Salvo: {}", c.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                    true
                }
                Err(_) => false,
            }
        } else {
            false
        }
    }
    fn salvar_como(&mut self) {
        let buf = dir_do_exe();
        let finder = buf.join(nomes::FINDER_EXE);
        let resultado = std::env::temp_dir().join("larpmac_textedit_salvar.txt");
        let _ = std::fs::remove_file(&resultado);
        self.aguardando_salvar = Some(resultado.clone());
        let ini = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        let nome_padrao = self.caminho.as_ref().and_then(|c| c.file_name().map(|s| format!("--nome={}", s.to_string_lossy()))).unwrap_or_else(|| "--nome=Sem título.txt".into());
        let _ = std::process::Command::new(&finder)
            .arg("--escolher=save")
            .arg(format!("--inicial={ini}"))
            .arg(nome_padrao)
            .env("LARPMAC_FINDER_RESULT", &resultado)
            .spawn();
    }
    fn abrir_picker(&mut self) {
        let buf = dir_do_exe();
        let finder = buf.join(nomes::FINDER_EXE);
        let resultado = std::env::temp_dir().join("larpmac_textedit_abrir.txt");
        let _ = std::fs::remove_file(&resultado);
        self.aguardando_abrir = Some(resultado.clone());
        let ini = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        let _ = std::process::Command::new(&finder)
            .arg("--escolher=open")
            .arg(format!("--inicial={ini}"))
            .env("LARPMAC_FINDER_RESULT", &resultado)
            .spawn();
    }
}

fn dir_do_exe() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        let titulo = self.caminho.as_ref().map(|c| c.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).unwrap_or_else(|| "Sem título".into());
        d.texto_linha(&titulo, 16.0, 24.0, 320.0, 15.0, true, pal.texto, Alinhar::Esquerda);
        let mut bx = w - 560.0;
        for (rot, acao) in [("Abrir…", "abrir"), ("Salvar", "salvar"), ("Salvar como…", "salvarcomo"), ("Imprimir", "imprimir"), ("A−", "menos"), ("A+", "mais")] {
            let bw = if rot.len() > 8 { 120.0 } else { 84.0 };
            let r = Retangulo::novo(bx, 8.0, bw, 32.0);
            d.vidro(r, 9.0);
            d.texto_linha(rot, r.x, r.y + 16.0, r.w, 13.0, true, pal.texto, Alinhar::Centro);
            self.botoes.push((r, acao.into()));
            bx += bw + 8.0;
        }
        // paper
        let papel = Retangulo::novo(28.0, 52.0, w - 56.0, h - 92.0);
        d.retangulo(papel, 6.0, if pal.claro { (0.99, 0.99, 0.99, 0.98) } else { (0.16, 0.16, 0.19, 0.97) });
        let cor_papel = if pal.claro { (0.12, 0.12, 0.14, 1.0) } else { (0.92, 0.93, 0.95, 1.0) };
        let lh = 22.0 * self.zoom;
        let visiveis = ((papel.h - 28.0) / lh) as usize;
        for vis in 0..visiveis {
            let li = (self.scroll as usize) + vis;
            if li >= self.linhas.len() {
                break;
            }
            let y = papel.y + 14.0 + (vis as f32) * lh;
            if li == self.caret_linha {
                d.retangulo(Retangulo::novo(papel.x + 10.0, y - 3.0, papel.w - 20.0, lh), 4.0, (0.05, 0.42, 0.95, 0.12));
            }
            d.texto_linha(&self.linhas[li], papel.x + 18.0, y + lh / 2.0, papel.w - 36.0, 14.5 * self.zoom, false, cor_papel, Alinhar::Esquerda);
        }
        // caret
        if self.caret_linha >= self.scroll as usize && self.caret_linha < self.linhas.len() {
            let antes = self.linhas[self.caret_linha].chars().take(self.caret_col).count() as f32;
            let cx = papel.x + 18.0 + antes * 7.4 * self.zoom;
            let cy = papel.y + 14.0 + ((self.caret_linha - self.scroll as usize) as f32) * lh;
            d.retangulo(Retangulo::novo(cx, cy + 2.0, 2.0, lh - 4.0), 1.0, pal.acento);
        }
        let palavras = self.linhas.join(" ").split_whitespace().count();
        let status = if self.mensagem.is_empty() {
            format!("{palavras} palavras")
        } else {
            format!("{palavras} palavras • {}", self.mensagem)
        };
        d.texto_linha(&status, 16.0, h - 16.0, w - 32.0, 11.5, false, pal.texto_dim, Alinhar::Esquerda);
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "abrir" => self.abrir_picker(),
                    "salvar" => {
                        if !self.salvar_direto() {
                            self.salvar_como();
                        }
                    }
                    "salvarcomo" => self.salvar_como(),
                    "imprimir" => {
                        self.salvar_direto();
                        if let Some(c) = &self.caminho {
                            let wide: Vec<u16> = c.to_string_lossy().encode_utf16().chain([0]).collect();
                            unsafe {
                                let _ = windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::PCWSTR::from_raw("print\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()), windows::core::PCWSTR(wide.as_ptr()), windows::core::PCWSTR::null(), windows::core::PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
                            }
                        }
                    }
                    "menos" => self.zoom = (self.zoom * 0.9).max(0.6),
                    "mais" => self.zoom = (self.zoom * 1.1).min(2.5),
                    _ => {}
                }
                return;
            }
        }
        // click on paper: approximate caret
        let lh = 22.0 * self.zoom;
        if y > 62.0 {
            let linha = self.scroll as usize + ((y - 66.0) / lh) as usize;
            if linha < self.linhas.len() {
                self.caret_linha = linha;
                let col = (((x - 46.0) / (7.4 * self.zoom)) as i32).max(0) as usize;
                self.caret_col = col.min(self.linhas[linha].chars().count());
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if c == '\r' || c == '\n' {
            let (l, col) = (self.caret_linha, self.caret_col);
            if l < self.linhas.len() {
                let v: Vec<char> = self.linhas[l].chars().collect();
                let cc = col.min(v.len());
                self.linhas[l] = v[..cc].iter().collect();
                self.linhas.insert(l + 1, v[cc..].iter().collect());
                self.caret_linha = l + 1;
                self.caret_col = 0;
            }
            return;
        }
        if c < ' ' {
            return;
        }
        let (l, col) = (self.caret_linha, self.caret_col);
        if l < self.linhas.len() {
            let mut v: Vec<char> = self.linhas[l].chars().collect();
            let cc = col.min(v.len());
            v.insert(cc, c);
            self.linhas[l] = v.into_iter().collect();
            self.caret_col = cc + 1;
            self.mensagem.clear();
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 => {
                let (l, col) = (self.caret_linha, self.caret_col);
                if l < self.linhas.len() {
                    if col > 0 {
                        let mut v: Vec<char> = self.linhas[l].chars().collect();
                        let cc = col.min(v.len());
                        if cc > 0 {
                            v.remove(cc - 1);
                            self.linhas[l] = v.into_iter().collect();
                            self.caret_col = cc - 1;
                        }
                    } else if l > 0 {
                        let dir = self.linhas[l].clone();
                        self.linhas.remove(l);
                        self.caret_linha = l - 1;
                        let novo_col = self.linhas[l - 1].chars().count();
                        self.linhas[l - 1].push_str(&dir);
                        self.caret_col = novo_col;
                    }
                }
            }
            0x2E => {
                let (l, col) = (self.caret_linha, self.caret_col);
                if l < self.linhas.len() {
                    let mut v: Vec<char> = self.linhas[l].chars().collect();
                    if col < v.len() {
                        v.remove(col);
                        self.linhas[l] = v.into_iter().collect();
                    }
                }
            }
            0x25 => self.caret_col = self.caret_col.saturating_sub(1),
            0x27 => {
                if self.caret_linha < self.linhas.len() {
                    self.caret_col = (self.caret_col + 1).min(self.linhas[self.caret_linha].chars().count());
                }
            }
            0x26 => {
                if self.caret_linha > 0 {
                    self.caret_linha -= 1;
                    self.caret_col = self.caret_col.min(self.linhas[self.caret_linha].chars().count());
                    if (self.caret_linha as i32) < self.scroll {
                        self.scroll -= 1;
                    }
                }
            }
            0x28 => {
                if self.caret_linha + 1 < self.linhas.len() {
                    self.caret_linha += 1;
                    self.caret_col = self.caret_col.min(self.linhas[self.caret_linha].chars().count());
                }
            }
            0x53 => {
                // Ctrl+S
                unsafe {
                    let ctrl = windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x11) as u16 & 0x8000 != 0;
                    if ctrl && !self.salvar_direto() {
                        self.salvar_como();
                    }
                }
            }
            _ => {}
        }
    }
    fn temporizador(&mut self) {
        if let Some(arq) = self.aguardando_salvar.clone() {
            if arq.exists() {
                if let Ok(txt) = std::fs::read_to_string(&arq) {
                    let p = txt.trim();
                    if !p.is_empty() {
                        self.caminho = Some(PathBuf::from(p));
                        self.salvar_direto();
                    }
                }
                let _ = std::fs::remove_file(&arq);
                self.aguardando_salvar = None;
            }
        }
        if let Some(arq) = self.aguardando_abrir.clone() {
            if arq.exists() {
                if let Ok(txt) = std::fs::read_to_string(&arq) {
                    let p = txt.trim();
                    if !p.is_empty() {
                        self.abrir(Path::new(p));
                    }
                }
                let _ = std::fs::remove_file(&arq);
                self.aguardando_abrir = None;
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn main() {
    let arg = std::env::args().nth(1).map(PathBuf::from);
    std::process::exit(rodar("TextEdit", "LarpMacTextEdit", 880.0, 600.0, App::novo(arg)));
}
