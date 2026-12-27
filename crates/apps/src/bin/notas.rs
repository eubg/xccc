#![windows_subsystem = "windows"]
//! Notas — plain-text notes stored in %LOCALAPPDATA%\LarpMac\notas.

use std::path::PathBuf;

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

fn pasta_notas() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join(nomes::DATA_SUBDIR).join("notas");
    let _ = std::fs::create_dir_all(&d);
    d
}

#[derive(Clone)]
struct NotaInfo {
    arquivo: PathBuf,
    titulo: String,
}

struct App {
    notas: Vec<NotaInfo>,
    sel: Option<usize>,
    linhas: Vec<String>,
    caret_linha: usize,
    caret_col: usize,
    botoes: Vec<(Retangulo, String)>,
    editor_x: f32,
}

impl App {
    fn novo() -> App {
        let mut a = App { notas: Vec::new(), sel: None, linhas: vec![String::new()], caret_linha: 0, caret_col: 0, botoes: Vec::new(), editor_x: 210.0 };
        a.recarregar_lista();
        if !a.notas.is_empty() {
            a.abrir(0);
        }
        a
    }
    fn recarregar_lista(&mut self) {
        let pasta = pasta_notas();
        let mut v = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&pasta) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().map(|x| x.eq_ignore_ascii_case("txt")).unwrap_or(false) {
                    let titulo = std::fs::read_to_string(&p).ok().and_then(|t| t.lines().next().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).unwrap_or_else(|| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                    v.push(NotaInfo { arquivo: p, titulo });
                }
            }
        }
        v.sort_by_key(|n| n.titulo.to_lowercase());
        self.notas = v;
    }
    fn abrir(&mut self, i: usize) {
        if let Some(n) = self.notas.get(i) {
            self.sel = Some(i);
            let txt = std::fs::read_to_string(&n.arquivo).unwrap_or_default();
            self.linhas = if txt.is_empty() { vec![String::new()] } else { txt.lines().map(|s| s.to_string()).collect() };
            if self.linhas.is_empty() {
                self.linhas.push(String::new());
            }
            self.caret_linha = 0;
            self.caret_col = 0;
        }
    }
    fn salvar(&mut self) {
        let Some(i) = self.sel else { return };
        let Some(n) = self.notas.get(i) else { return };
        let texto = self.linhas.join("\n");
        let _ = std::fs::write(&n.arquivo, texto);
    }
    fn nova(&mut self) {
        let pasta = pasta_notas();
        let nome = format!("nota-{}.txt", sorteio());
        let caminho = pasta.join(&nome);
        let _ = std::fs::write(&caminho, "Nova nota\n");
        self.recarregar_lista();
        if let Some(pos) = self.notas.iter().position(|n| n.arquivo == caminho) {
            self.abrir(pos);
            self.caret_linha = 0;
            self.caret_col = 999;
            self.caret_col = self.linhas[0].chars().count();
        }
    }
    fn apagar(&mut self) {
        if let Some(i) = self.sel {
            if let Some(n) = self.notas.get(i) {
                let _ = std::fs::remove_file(&n.arquivo);
            }
            self.recarregar_lista();
            self.sel = if self.notas.is_empty() { None } else { Some(0) };
            if !self.notas.is_empty() {
                self.abrir(0);
            } else {
                self.linhas = vec![String::new()];
            }
        }
    }
}

fn sorteio() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        // sidebar
        let sb = Retangulo::novo(0.0, 0.0, 200.0, h);
        d.vidro(sb, 0.0);
        let mut y = 12.0;
        for (i, n) in self.notas.iter().enumerate() {
            let r = Retangulo::novo(8.0, y, 184.0, 44.0);
            if self.sel == Some(i) {
                d.vidro(r, 10.0);
            }
            d.texto_linha(&n.titulo, r.x + 12.0, r.y + 16.0, r.w - 20.0, 13.5, self.sel == Some(i), d.paleta.texto, Alinhar::Esquerda);
            let previa = std::fs::read_to_string(&n.arquivo).ok().and_then(|t| t.lines().nth(1).map(|s| s.trim().to_string())).unwrap_or_default();
            if !previa.is_empty() {
                d.texto_linha(&previa, r.x + 12.0, r.y + 34.0, r.w - 20.0, 11.0, false, d.paleta.texto_dim, Alinhar::Esquerda);
            }
            self.botoes.push((r, format!("nota:{i}")));
            y += 48.0;
        }
        // toolbar of editor
        let ex = self.editor_x;
        let nova = Retangulo::novo(ex, 10.0, 110.0, 32.0);
        d.vidro(nova, 9.0);
        d.texto_linha("＋ Nova Nota", nova.x, nova.y + 16.0, nova.w, 12.5, true, d.paleta.texto, Alinhar::Centro);
        self.botoes.push((nova, "nova".into()));
        let apagar = Retangulo::novo(ex + 120.0, 10.0, 96.0, 32.0);
        d.vidro(apagar, 9.0);
        d.texto_linha("Apagar", apagar.x, apagar.y + 16.0, apagar.w, 12.5, false, (0.92, 0.30, 0.25, 1.0), Alinhar::Centro);
        self.botoes.push((apagar, "apagar".into()));
        let contagem: String = self.linhas.join("\n").chars().count().to_string();
        let palavras = self.linhas.join(" ").split_whitespace().count().to_string();
        d.texto_linha(&format!("{palavras} palavras • {contagem} caracteres"), ex + 230.0, 26.0, w - ex - 240.0, 11.5, false, d.paleta.texto_dim, Alinhar::Esquerda);
        // editor lines
        let lh = 22.0;
        let mut ly = 58.0;
        for (i, linha) in self.linhas.iter().enumerate() {
            let negrito = i == 0 && self.sel.is_some();
            if self.caret_linha == i {
                d.retangulo(Retangulo::novo(ex + 8.0, ly - 2.0, w - ex - 16.0, lh), 6.0, (0.5, 0.5, 0.55, 0.18));
            }
            let mostrar = if linha.is_empty() && i == self.caret_linha { " ".to_string() } else { linha.clone() };
            d.texto_linha(&mostrar, ex + 16.0, ly + lh / 2.0, w - ex - 32.0, if negrito { 15.0 } else { 13.5 }, negrito, d.paleta.texto, Alinhar::Esquerda);
            ly += lh;
        }
        // caret block (approximation)
        if self.caret_linha < self.linhas.len() {
            let antes: String = self.linhas[self.caret_linha].chars().take(self.caret_col).collect();
            let cx = ex + 16.0 + (antes.chars().count() as f32) * 7.2;
            let cy = 58.0 + (self.caret_linha as f32) * lh;
            d.retangulo(Retangulo::novo(cx, cy + 2.0, 2.0, 18.0), 1.0, d.paleta.acento);
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, acao) in self.botoes.clone() {
            if r.contem(x, y) {
                if let Some(i) = acao.strip_prefix("nota:").and_then(|s| s.parse::<usize>().ok()) {
                    self.abrir(i);
                } else if acao == "nova" {
                    self.nova();
                } else if acao == "apagar" {
                    self.apagar();
                }
                return;
            }
        }
        // editor click: place caret
        if x >= self.editor_x && y >= 54.0 {
            let linha = ((y - 58.0) / 22.0) as usize;
            if linha < self.linhas.len() {
                self.caret_linha = linha;
                // col approximation by x
                let col = (((x - self.editor_x - 16.0) / 7.2) as i32).max(0) as usize;
                self.caret_col = col.min(self.linhas[linha].chars().count());
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if c == '\r' || c == '\n' {
            let (l, col) = (self.caret_linha, self.caret_col);
            if l < self.linhas.len() {
                let bytes: Vec<char> = self.linhas[l].chars().collect();
                let c2 = col.min(bytes.len());
                let esq: String = bytes[..c2].iter().collect();
                let dir: String = bytes[c2..].iter().collect();
                self.linhas[l] = esq;
                self.linhas.insert(l + 1, dir);
                self.caret_linha = l + 1;
                self.caret_col = 0;
                self.salvar();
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
            self.salvar();
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 => {
                // backspace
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
                    self.salvar();
                }
            }
            0x2E => {
                // delete (forward)
                let (l, col) = (self.caret_linha, self.caret_col);
                if l < self.linhas.len() {
                    let mut v: Vec<char> = self.linhas[l].chars().collect();
                    if col < v.len() {
                        v.remove(col);
                        self.linhas[l] = v.into_iter().collect();
                        self.salvar();
                    }
                }
            }
            0x25 => self.caret_col = self.caret_col.saturating_sub(1), // left
            0x27 => {
                // right
                if self.caret_linha < self.linhas.len() {
                    self.caret_col = (self.caret_col + 1).min(self.linhas[self.caret_linha].chars().count());
                }
            }
            0x26 => {
                // up
                if self.caret_linha > 0 {
                    self.caret_linha -= 1;
                    self.caret_col = self.caret_col.min(self.linhas[self.caret_linha].chars().count());
                }
            }
            0x28 => {
                // down
                if self.caret_linha + 1 < self.linhas.len() {
                    self.caret_linha += 1;
                    self.caret_col = self.caret_col.min(self.linhas[self.caret_linha].chars().count());
                }
            }
            _ => {}
        }
    }
}

fn main() {
    std::process::exit(rodar("Notas", "LarpMacNotes", 760.0, 520.0, App::novo()));
}
