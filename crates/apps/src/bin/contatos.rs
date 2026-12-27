#![windows_subsystem = "windows"]
//! Contatos — address book stored as nome|telefone|email|notas lines.

use std::path::PathBuf;

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

#[derive(Clone, Default)]
struct Contato {
    nome: String,
    telefone: String,
    email: String,
    notas: String,
}

fn arquivo() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join(nomes::DATA_SUBDIR);
    let _ = std::fs::create_dir_all(&d);
    d.join("contatos.txt")
}

fn ler() -> Vec<Contato> {
    let Ok(t) = std::fs::read_to_string(arquivo()) else { return Vec::new() };
    t.lines()
        .filter_map(|l| {
            let mut p = l.splitn(4, '|');
            Some(Contato {
                nome: p.next()?.to_string(),
                telefone: p.next().unwrap_or("").to_string(),
                email: p.next().unwrap_or("").to_string(),
                notas: p.next().unwrap_or("").to_string(),
            })
        })
        .collect()
}

fn escrever(lista: &[Contato]) {
    let s: Vec<String> = lista.iter().map(|c| format!("{}|{}|{}|{}", c.nome.replace('|', " "), c.telefone.replace('|', " "), c.email.replace('|', " "), c.notas.replace('|', " "))).collect();
    let _ = std::fs::write(arquivo(), s.join("\n"));
}

struct App {
    contatos: Vec<Contato>,
    sel: Option<usize>,
    editando: Contato,
    campo: Option<usize>, // 0 nome 1 tel 2 email 3 notas
    botoes: Vec<(Retangulo, String)>,
    linhas: Vec<(Retangulo, usize)>,
    campos: Vec<(Retangulo, usize)>,
}

impl App {
    fn novo() -> App {
        let mut v = ler();
        v.sort_by_key(|c| c.nome.to_lowercase());
        App { contatos: v, sel: None, editando: Contato::default(), campo: None, botoes: Vec::new(), linhas: Vec::new(), campos: Vec::new() }
    }
    fn salvar_tudo(&mut self) {
        escrever(&self.contatos);
    }
    fn aplicar_edicao(&mut self) {
        if self.editando.nome.trim().is_empty() {
            return;
        }
        if let Some(i) = self.sel {
            if i < self.contatos.len() {
                self.contatos[i] = self.editando.clone();
            }
        } else {
            self.contatos.push(self.editando.clone());
            self.sel = Some(self.contatos.len() - 1);
        }
        self.contatos.sort_by_key(|c| c.nome.to_lowercase());
        // reselect by name
        let nome = self.editando.nome.clone();
        self.sel = self.contatos.iter().position(|c| c.nome == nome);
        self.salvar_tudo();
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        self.linhas.clear();
        self.campos.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        // list (left)
        let sb = Retangulo::novo(0.0, 0.0, 240.0, h);
        d.vidro(sb, 0.0);
        let mut y = 14.0;
        for (i, c) in self.contatos.iter().enumerate() {
            let r = Retangulo::novo(8.0, y, 224.0, 40.0);
            if self.sel == Some(i) {
                d.vidro(r, 9.0);
            }
            d.circulo(r.x + 22.0, r.y + 20.0, 14.0, pal.acento);
            let ini: String = c.nome.chars().take(1).collect();
            d.texto_linha(&ini, r.x + 12.0, r.y + 20.0, 20.0, 13.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
            d.texto_linha(&c.nome, r.x + 44.0, r.y + 16.0, r.w - 52.0, 13.5, self.sel == Some(i), pal.texto, Alinhar::Esquerda);
            if !c.telefone.is_empty() {
                d.texto_linha(&c.telefone, r.x + 44.0, r.y + 32.0, r.w - 52.0, 11.0, false, pal.texto_dim, Alinhar::Esquerda);
            }
            self.linhas.push((r, i));
            y += 44.0;
            if y > h - 60.0 {
                break;
            }
        }
        if self.contatos.is_empty() {
            d.texto_linha("Nenhum contato.", 16.0, y + 20.0, 210.0, 12.5, false, pal.texto_dim, Alinhar::Esquerda);
        }
        // editor (right)
        let ex = 264.0;
        let ew = w - ex - 20.0;
        d.texto_linha("Contato", ex, 28.0, ew, 18.0, true, pal.texto, Alinhar::Esquerda);
        let rotulos = [("Nome", self.editando.nome.clone()), ("Telefone", self.editando.telefone.clone()), ("E-mail", self.editando.email.clone()), ("Notas", self.editando.notas.clone())];
        let mut fy = 64.0;
        for (i, (rot, val)) in rotulos.iter().enumerate() {
            d.texto_linha(rot, ex, fy + 10.0, 90.0, 12.5, true, pal.texto_dim, Alinhar::Esquerda);
            let campo = Retangulo::novo(ex + 96.0, fy, ew - 96.0, 36.0);
            let focado = self.campo == Some(i);
            if focado {
                d.vidro(campo, 9.0);
            } else {
                d.vidro(campo, 9.0);
            }
            let mostrar = if val.is_empty() { " ".to_string() } else { val.clone() };
            d.texto_linha(&mostrar, campo.x + 12.0, campo.y + 18.0, campo.w - 24.0, 13.5, focado, pal.texto, Alinhar::Esquerda);
            self.campos.push((campo, i));
            fy += 48.0;
        }
        fy += 10.0;
        let salvar = Retangulo::novo(ex, fy, 130.0, 38.0);
        d.retangulo(salvar, 11.0, pal.acento);
        d.texto_linha("Salvar", salvar.x, salvar.y + 19.0, salvar.w, 13.5, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        self.botoes.push((salvar, "salvar".into()));
        let novo = Retangulo::novo(ex + 142.0, fy, 110.0, 38.0);
        d.vidro(novo, 11.0);
        d.texto_linha("Novo", novo.x, novo.y + 19.0, novo.w, 13.5, true, pal.texto, Alinhar::Centro);
        self.botoes.push((novo, "novo".into()));
        let apagar = Retangulo::novo(ex + 264.0, fy, 110.0, 38.0);
        d.vidro(apagar, 11.0);
        d.texto_linha("Apagar", apagar.x, apagar.y + 19.0, apagar.w, 13.5, self.sel.is_some(), if self.sel.is_some() { (0.92, 0.30, 0.25, 1.0) } else { pal.texto_dim }, Alinhar::Centro);
        self.botoes.push((apagar, "apagar".into()));
        fy += 60.0;
        d.texto_linha("Clique num campo e digite. Tab troca de campo.", ex, fy + 10.0, ew, 11.5, false, pal.texto_dim, Alinhar::Esquerda);
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, i) in self.campos.clone() {
            if r.contem(x, y) {
                self.campo = Some(i);
                return;
            }
        }
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "salvar" => self.aplicar_edicao(),
                    "novo" => {
                        self.sel = None;
                        self.editando = Contato::default();
                        self.campo = Some(0);
                    }
                    "apagar" => {
                        if let Some(i) = self.sel {
                            if i < self.contatos.len() {
                                self.contatos.remove(i);
                                self.sel = None;
                                self.editando = Contato::default();
                                self.salvar_tudo();
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
        }
        for (r, i) in self.linhas.clone() {
            if r.contem(x, y) {
                self.sel = Some(i);
                if let Some(c) = self.contatos.get(i) {
                    self.editando = c.clone();
                }
                self.campo = None;
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        let Some(campo) = self.campo else { return };
        if c < ' ' || c == '|' {
            return;
        }
        match campo {
            0 => self.editando.nome.push(c),
            1 => self.editando.telefone.push(c),
            2 => self.editando.email.push(c),
            _ => self.editando.notas.push(c),
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x09 => {
                // Tab cycles fields
                let cur = self.campo.unwrap_or(0);
                self.campo = Some((cur + 1) % 4);
            }
            0x08 => {
                let Some(campo) = self.campo else { return };
                match campo {
                    0 => {
                        self.editando.nome.pop();
                    }
                    1 => {
                        self.editando.telefone.pop();
                    }
                    2 => {
                        self.editando.email.pop();
                    }
                    _ => {
                        self.editando.notas.pop();
                    }
                }
            }
            0x0D => self.aplicar_edicao(),
            _ => {}
        }
    }
}

fn main() {
    std::process::exit(rodar("Contatos", "LarpMacContacts", 780.0, 520.0, App::novo()));
}
