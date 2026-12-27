#![windows_subsystem = "windows"]
//! Lembretes — checklist backed by lembretes.txt (date|done|text lines),
//! shared with Calendário. `--data=YYYY-MM-DD` preselects a date filter.

use std::path::PathBuf;

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

#[derive(Clone)]
struct Item {
    data: String, // "" = sem data
    feito: bool,
    texto: String,
}

fn arquivo() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join(nomes::DATA_SUBDIR);
    let _ = std::fs::create_dir_all(&d);
    d.join("lembretes.txt")
}

fn ler() -> Vec<Item> {
    let Ok(t) = std::fs::read_to_string(arquivo()) else { return Vec::new() };
    t.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '|');
            let data = p.next()?.to_string();
            let feito = p.next()? == "1";
            let texto = p.next()?.to_string();
            Some(Item { data, feito, texto })
        })
        .collect()
}

fn escrever(itens: &[Item]) {
    let s: Vec<String> = itens.iter().map(|i| format!("{}|{}|{}", i.data, if i.feito { 1 } else { 0 }, i.texto)).collect();
    let _ = std::fs::write(arquivo(), s.join("\n"));
}

struct App {
    itens: Vec<Item>,
    sel: Option<usize>,
    novo_texto: String,
    novo_foco: bool,
    data_filtro: Option<String>,
    botoes: Vec<(Retangulo, String)>,
    linhas: Vec<(Retangulo, usize)>,
}

impl App {
    fn novo(filtro: Option<String>) -> App {
        let mut a = App { itens: ler(), sel: None, novo_texto: String::new(), novo_foco: true, data_filtro: filtro, botoes: Vec::new(), linhas: Vec::new() };
        a.itens.sort_by_key(|i| (i.feito, i.data.clone(), i.texto.to_lowercase()));
        a
    }
    fn salvar(&mut self) {
        escrever(&self.itens);
    }
    fn adicionar(&mut self) {
        let t = self.novo_texto.trim().to_string();
        if t.is_empty() {
            return;
        }
        self.itens.push(Item { data: self.data_filtro.clone().unwrap_or_default(), feito: false, texto: t });
        self.itens.sort_by_key(|i| (i.feito, i.data.clone(), i.texto.to_lowercase()));
        self.novo_texto.clear();
        self.salvar();
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        self.linhas.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        let titulo = match &self.data_filtro {
            Some(data) => format!("Lembretes — {data}"),
            None => "Lembretes".into(),
        };
        d.texto_linha(&titulo, 20.0, 30.0, w - 300.0, 20.0, true, pal.texto, Alinhar::Esquerda);
        let limpar = Retangulo::novo(w - 200.0, 12.0, 180.0, 34.0);
        d.vidro(limpar, 10.0);
        d.texto_linha("Limpar concluídos", limpar.x, limpar.y + 17.0, limpar.w, 12.5, true, pal.texto, Alinhar::Centro);
        self.botoes.push((limpar, "limpar".into()));

        let mut y = 66.0;
        let mut visiveis = 0;
        for (i, item) in self.itens.iter().enumerate() {
            if let Some(f) = &self.data_filtro {
                if &item.data != f {
                    continue;
                }
            }
            visiveis += 1;
            let r = Retangulo::novo(16.0, y, w - 32.0, 38.0);
            if self.sel == Some(i) {
                d.vidro(r, 9.0);
            }
            // checkbox
            let cb = Retangulo::novo(r.x + 12.0, r.y + 9.0, 20.0, 20.0);
            if item.feito {
                d.circulo(cb.x + 10.0, cb.y + 10.0, 10.0, pal.acento);
                d.texto_linha("✓", cb.x, cb.y + 10.0, 20.0, 12.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
            } else {
                d.retangulo(cb, 10.0, (0.55, 0.55, 0.58, 0.6));
            }
            let cor = if item.feito { pal.texto_dim } else { pal.texto };
            d.texto_linha(&item.texto, r.x + 42.0, r.y + 19.0, r.w - 160.0, 13.5, self.sel == Some(i), cor, Alinhar::Esquerda);
            if !item.data.is_empty() {
                d.texto_linha(&item.data, r.x + r.w - 130.0, r.y + 19.0, 118.0, 11.5, false, pal.texto_dim, Alinhar::Direita);
            }
            self.linhas.push((r, i));
            y += 42.0;
            if y > h - 110.0 {
                break;
            }
        }
        if visiveis == 0 {
            d.texto_linha("Nada por aqui. Adicione um lembrete abaixo.", 20.0, y + 14.0, w - 40.0, 13.0, false, pal.texto_dim, Alinhar::Esquerda);
        }
        // new item field
        let fy = h - 84.0;
        let campo = Retangulo::novo(16.0, fy, w - 160.0, 44.0);
        d.vidro(campo, 12.0);
        let t = if self.novo_texto.is_empty() { "Novo lembrete…".to_string() } else { self.novo_texto.clone() };
        let cor = if self.novo_texto.is_empty() { pal.texto_dim } else { pal.texto };
        d.texto_linha(&t, campo.x + 14.0, campo.y + 22.0, campo.w - 24.0, 14.0, false, cor, Alinhar::Esquerda);
        self.botoes.push((campo, "campo".into()));
        let add = Retangulo::novo(w - 136.0, fy, 120.0, 44.0);
        d.retangulo(add, 12.0, pal.acento);
        d.texto_linha("Adicionar", add.x, add.y + 22.0, add.w, 13.5, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        self.botoes.push((add, "add".into()));
        let apagar = Retangulo::novo(16.0, fy + 56.0, 150.0, 30.0);
        d.vidro(apagar, 9.0);
        d.texto_linha("Apagar selecionado", apagar.x, apagar.y + 15.0, apagar.w, 12.0, self.sel.is_some(), if self.sel.is_some() { (0.92, 0.30, 0.25, 1.0) } else { pal.texto_dim }, Alinhar::Centro);
        self.botoes.push((apagar, "apagar".into()));
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "campo" => self.novo_foco = true,
                    "add" => self.adicionar(),
                    "apagar" => {
                        if let Some(i) = self.sel {
                            if i < self.itens.len() {
                                self.itens.remove(i);
                                self.sel = None;
                                self.salvar();
                            }
                        }
                    }
                    "limpar" => {
                        self.itens.retain(|i| !i.feito);
                        self.sel = None;
                        self.salvar();
                    }
                    _ => {}
                }
                return;
            }
        }
        for (r, i) in self.linhas.clone() {
            if r.contem(x, y) {
                // left third toggles, rest selects
                if x < r.x + 40.0 {
                    if let Some(item) = self.itens.get_mut(i) {
                        item.feito = !item.feito;
                    }
                    self.itens.sort_by_key(|it| (it.feito, it.data.clone(), it.texto.to_lowercase()));
                    self.salvar();
                } else {
                    self.sel = Some(i);
                }
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if self.novo_foco && c >= ' ' {
            self.novo_texto.push(c);
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 if self.novo_foco => {
                self.novo_texto.pop();
            }
            0x0D if self.novo_foco => self.adicionar(),
            0x2E => {
                if let Some(i) = self.sel {
                    if i < self.itens.len() {
                        self.itens.remove(i);
                        self.sel = None;
                        self.salvar();
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let mut filtro: Option<String> = None;
    for a in std::env::args().skip(1) {
        if let Some(d) = a.strip_prefix("--data=") {
            filtro = Some(d.to_string());
        }
    }
    std::process::exit(rodar("Lembretes", "LarpMacReminders", 640.0, 560.0, App::novo(filtro)));
}
