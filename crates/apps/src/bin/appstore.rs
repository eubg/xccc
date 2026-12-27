#![windows_subsystem = "windows"]
//! App Store — curated shelf: the LarpMac apps (launch instantly) plus a
//! few useful web destinations.

use std::path::PathBuf;

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

fn dir_do_exe() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

struct ItemLoja {
    nome: &'static str,
    desc: &'static str,
    exe: Option<&'static str>, // our binary file name
    url: Option<&'static str>,
   args: &'static str,
}

const CATALOGO: &[ItemLoja] = &[
    ItemLoja { nome: "Finder", desc: "Explorador de arquivos do LarpMac", exe: Some(nomes::FINDER_EXE), url: None, args: "" },
    ItemLoja { nome: "Safari", desc: "Navegador web do LarpMac", exe: Some(nomes::SAFARI_EXE), url: None, args: "" },
    ItemLoja { nome: "Terminal", desc: "Console cmd.exe com cara de Mac", exe: Some(nomes::TERMINAL_EXE), url: None, args: "" },
    ItemLoja { nome: "Calculadora", desc: "Aritmética com expressões", exe: Some(nomes::CALC_EXE), url: None, args: "" },
    ItemLoja { nome: "Notas", desc: "Notas em texto puro, sincronizadas em disco", exe: Some(nomes::NOTES_EXE), url: None, args: "" },
    ItemLoja { nome: "TextEdit", desc: "Editor de textos com papel", exe: Some(nomes::TEXTEDIT_EXE), url: None, args: "" },
    ItemLoja { nome: "Fotos", desc: "Sua biblioteca de Imagens com miniaturas reais", exe: Some(nomes::PHOTOS_EXE), url: None, args: "" },
    ItemLoja { nome: "Música", desc: "Reprodutor da pasta Música (MCI)", exe: Some(nomes::MUSIC_EXE), url: None, args: "" },
    ItemLoja { nome: "Mapas", desc: "Mapas OpenStreetMap ao vivo", exe: Some(nomes::MAPS_EXE), url: None, args: "" },
    ItemLoja { nome: "Tempo", desc: "Previsão Open-Meteo para suas cidades", exe: Some(nomes::WEATHER_EXE), url: None, args: "" },
    ItemLoja { nome: "GitHub — LarpMac", desc: "Código-fonte e releases do projeto", exe: None, url: Some("https://github.com/search?q=LarpMac&type=repositories"), args: "" },
    ItemLoja { nome: "OpenStreetMap", desc: "O mapa aberto do mundo", exe: None, url: Some("https://www.openstreetmap.org"), args: "" },
    ItemLoja { nome: "Open-Meteo", desc: "Dados meteorológicos abertos", exe: None, url: Some("https://open-meteo.com"), args: "" },
];

struct App {
    botoes: Vec<(Retangulo, usize)>,
    busca: String,
    focando_busca: bool,
    abertos: Vec<bool>,
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let pal = d.paleta;
        d.texto_linha("App Store", 22.0, 30.0, 320.0, 22.0, true, pal.texto, Alinhar::Esquerda);
        // search
        let campo = Retangulo::novo(w - 290.0, 14.0, 268.0, 34.0);
        d.vidro(campo, 10.0);
        let t = if self.busca.is_empty() { "Buscar".to_string() } else { self.busca.clone() };
        let cor = if self.busca.is_empty() { pal.texto_dim } else { pal.texto };
        d.texto_linha(&t, campo.x + 12.0, campo.y + 17.0, campo.w - 24.0, 13.0, false, cor, Alinhar::Esquerda);
        self.botoes.push((campo, usize::MAX));

        let q = self.busca.to_lowercase();
        let itens: Vec<usize> = CATALOGO.iter().enumerate().filter(|(_, i)| q.is_empty() || i.nome.to_lowercase().contains(&q) || i.desc.to_lowercase().contains(&q)).map(|(ix, _)| ix).collect();
        let cell = 168.0;
        let cols = (((w - 28.0) / cell) as usize).max(1);
        for (pos, ix) in itens.iter().enumerate() {
            let item = &CATALOGO[*ix];
            let col = (pos % cols) as f32;
            let row = (pos / cols) as f32;
            let x = 14.0 + col * cell;
            let y = 66.0 + row * 196.0;
            let card = Retangulo::novo(x, y, cell - 12.0, 182.0);
            d.vidro(card, 16.0);
            if let Some(exe) = item.exe {
                d.icone_arquivo(&dir_do_exe().join(exe).to_string_lossy(), card.x + 18.0, card.y + 14.0, 52.0);
            } else {
                d.circulo(card.x + 44.0, card.y + 40.0, 26.0, pal.acento);
            }
            d.texto(item.nome, Retangulo::novo(card.x + 14.0, card.y + 76.0, card.w - 28.0, 22.0), 15.0, true, pal.texto, Alinhar::Esquerda);
            d.texto(item.desc, Retangulo::novo(card.x + 14.0, card.y + 100.0, card.w - 28.0, 44.0), 11.5, false, pal.texto_dim, Alinhar::Esquerda);
            let aberto = self.abertos.get(*ix).copied().unwrap_or(false);
            let btn = Retangulo::novo(card.x + 14.0, card.y + card.h - 44.0, 86.0, 30.0);
            if aberto {
                d.vidro(btn, 15.0);
                d.texto_linha("ABRIR", btn.x, btn.y + 15.0, btn.w, 12.0, true, pal.texto, Alinhar::Centro);
            } else {
                d.retangulo(btn, 15.0, pal.acento);
                d.texto_linha("OBTER", btn.x, btn.y + 15.0, btn.w, 12.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
            }
            self.botoes.push((btn, *ix));
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, ix) in self.botoes.clone() {
            if r.contem(x, y) {
                if ix == usize::MAX {
                    self.focando_busca = true;
                    return;
                }
                let item = &CATALOGO[ix];
                if let Some(exe) = item.exe {
                    let alvo = dir_do_exe().join(exe);
                    let _ = std::process::Command::new(alvo).arg(item.args).spawn();
                } else if let Some(url) = item.url {
                    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
                    unsafe {
                        let _ = windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::PCWSTR::from_raw("open\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()), windows::core::PCWSTR(wide.as_ptr()), windows::core::PCWSTR::null(), windows::core::PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
                    }
                }
                if self.abertos.len() <= ix {
                    self.abertos.resize(ix + 1, false);
                }
                self.abertos[ix] = true;
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if self.focando_busca && c >= ' ' {
            self.busca.push(c);
        }
    }
    fn tecla(&mut self, vk: u32) {
        if vk == 0x08 && self.focando_busca {
            self.busca.pop();
        } else if vk == 0x1B {
            self.focando_busca = false;
            self.busca.clear();
        }
    }
}

fn main() {
    let app = App { botoes: Vec::new(), busca: String::new(), focando_busca: false, abertos: Vec::new() };
    std::process::exit(rodar("App Store", "LarpMacAppStore", 920.0, 620.0, app));
}
