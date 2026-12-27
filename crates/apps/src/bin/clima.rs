#![windows_subsystem = "windows"]
//! Tempo — live weather from Open-Meteo (no API key): geocoding search,
//! current conditions and a 7-day forecast. Falls back to a clear error
//! state when offline.

use std::sync::{Arc, Mutex};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};
use larpmac_comum::win::rede;

#[derive(Clone)]
struct Cidade {
    nome: String,
    lat: f64,
    lon: f64,
}

#[derive(Clone)]
struct Previsao {
    temp: f64,
    umidade: u32,
    vento: f64,
    codigo: u32,
    dias: Vec<(f64, f64, u32)>, // max, min, code
    cidade: String,
}

struct EstadoRede {
    previsao: Option<Previsao>,
    carregando: bool,
    erro: Option<String>,
}

struct App {
    cidades: Vec<Cidade>,
    sel: usize,
    estado: Arc<Mutex<EstadoRede>>,
    busca: String,
    buscando: bool,
    botoes: Vec<(Retangulo, String)>,
}

fn codigo_texto(c: u32) -> (&'static str, &'static str) {
    match c {
        0 => ("Céu limpo", "☀"),
        1 | 2 => ("Parcialmente nublado", "⛅"),
        3 => ("Nublado", "☁"),
        45 | 48 => ("Nevoeiro", "🌫"),
        51 | 53 | 55 => ("Garoa", "🌦"),
        61 | 63 | 65 | 80 | 81 | 82 => ("Chuva", "🌧"),
        66 | 67 => ("Chuva congelante", "🌧"),
        71 | 73 | 75 | 77 | 85 | 86 => ("Neve", "❄"),
        95 => ("Tempestade", "⛈"),
        96 | 99 => ("Tempestade com granizo", "⛈"),
        _ => ("—", "•"),
    }
}

fn extrair_numero(json: &str, chave: &str) -> Option<f64> {
    let padrao = format!("\"{chave}\":");
    let i = json.find(&padrao)? + padrao.len();
    let resto = &json[i..];
    let fim = resto.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.')).unwrap_or(resto.len());
    resto[..fim].trim().parse().ok()
}

fn extrair_lista(json: &str, chave: &str) -> Vec<f64> {
    let padrao = format!("\"{chave}\":[");
    let Some(i) = json.find(&padrao) else { return Vec::new() };
    let resto = &json[i + padrao.len()..];
    let fim = resto.find(']').unwrap_or(resto.len());
    resto[..fim].split(',').filter_map(|s| s.trim().parse().ok()).collect()
}

fn buscar_previsao(cidade: Cidade, destino: Arc<Mutex<EstadoRede>>) {
    {
        let mut e = destino.lock().unwrap();
        e.carregando = true;
        e.erro = None;
    }
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m&daily=temperature_2m_max,temperature_2m_min,weather_code&timezone=auto&forecast_days=7",
        cidade.lat, cidade.lon
    );
    match rede::http_get_texto(&url) {
        Some(json) => {
            let temp = extrair_numero(&json, "temperature_2m").unwrap_or(0.0);
            let umidade = extrair_numero(&json, "relative_humidity_2m").unwrap_or(0.0) as u32;
            let vento = extrair_numero(&json, "wind_speed_10m").unwrap_or(0.0);
            let codigo = extrair_numero(&json, "weather_code").unwrap_or(3.0) as u32;
            let maxs = extrair_lista(&json, "temperature_2m_max");
            let mins = extrair_lista(&json, "temperature_2m_min");
            let codes = extrair_lista(&json, "weather_code");
            let dias: Vec<(f64, f64, u32)> = maxs.iter().zip(mins.iter()).zip(codes.iter()).map(|((mx, mn), c)| (*mx, *mn, *c as u32)).collect();
            let mut e = destino.lock().unwrap();
            e.previsao = Some(Previsao { temp, umidade, vento, codigo, dias, cidade: cidade.nome.clone() });
            e.carregando = false;
        }
        None => {
            let mut e = destino.lock().unwrap();
            e.erro = Some("Sem conexão com o serviço de tempo. Verifique a rede e tente de novo.".into());
            e.carregando = false;
        }
    }
}

impl App {
    fn novo() -> App {
        let cidades = vec![
            Cidade { nome: "Bradford".into(), lat: 53.796, lon: -1.759 },
            Cidade { nome: "São Paulo".into(), lat: -23.550, lon: -46.633 },
            Cidade { nome: "Nova York".into(), lat: 40.713, lon: -74.006 },
            Cidade { nome: "Lisboa".into(), lat: 38.722, lon: -9.139 },
            Cidade { nome: "Tóquio".into(), lat: 35.689, lon: 139.692 },
        ];
        let estado = Arc::new(Mutex::new(EstadoRede { previsao: None, carregando: false, erro: None }));
        let mut app = App { cidades, sel: 0, estado: estado.clone(), busca: String::new(), buscando: false, botoes: Vec::new() };
        let c0 = app.cidades[0].clone();
        std::thread::spawn(move || buscar_previsao(c0, estado));
        app
    }
    fn selecionar(&mut self, i: usize) {
        self.sel = i;
        let c = self.cidades[i].clone();
        let destino = self.estado.clone();
        std::thread::spawn(move || buscar_previsao(c, destino));
    }
    fn pesquisar(&mut self) {
        let q = self.busca.trim().to_string();
        if q.is_empty() {
            return;
        }
        let destino = self.estado.clone();
        std::thread::spawn(move || {
            let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=pt&format=json", url_escape(&q));
            if let Some(json) = rede::http_get_texto(&url) {
                if let (Some(lat), Some(lon)) = (extrair_numero(&json, "latitude"), extrair_numero(&json, "longitude")) {
                    let nome = extrair_texto(&json, "name").unwrap_or(q.clone());
                    let pais = extrair_texto(&json, "country").unwrap_or_default();
                    let cidade = Cidade { nome: if pais.is_empty() { nome } else { format!("{nome}, {pais}") }, lat, lon };
                    buscar_previsao(cidade, destino);
                    return;
                }
            }
            let mut e = destino.lock().unwrap();
            e.erro = Some(format!("Cidade “{q}” não encontrada."));
            e.carregando = false;
        });
        self.busca.clear();
        self.buscando = false;
    }
}

fn extrair_texto(json: &str, chave: &str) -> Option<String> {
    let padrao = format!("\"{chave}\":\"");
    let i = json.find(&padrao)? + padrao.len();
    let resto = &json[i..];
    let fim = resto.find('"')?;
    Some(resto[..fim].to_string())
}

fn url_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.bytes() {
        match c {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(c as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{:02X}", c)),
        }
    }
    o
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        // sidebar cities
        let sb = Retangulo::novo(0.0, 0.0, 210.0, h);
        d.vidro(sb, 0.0);
        let mut y = 14.0;
        d.texto_linha("Cidades", 16.0, y + 10.0, 180.0, 12.0, true, pal.texto_dim, Alinhar::Esquerda);
        y += 30.0;
        for (i, c) in self.cidades.iter().enumerate() {
            let r = Retangulo::novo(8.0, y, 194.0, 36.0);
            if self.sel == i {
                d.vidro(r, 9.0);
            }
            d.texto_linha(&c.nome, r.x + 12.0, r.y + 18.0, r.w - 20.0, 13.5, self.sel == i, pal.texto, Alinhar::Esquerda);
            self.botoes.push((r, format!("cid:{i}")));
            y += 40.0;
        }
        y += 8.0;
        // search field
        let campo = Retangulo::novo(12.0, y, 186.0, 34.0);
        d.vidro(campo, 9.0);
        let t = if self.busca.is_empty() { "Buscar cidade…".to_string() } else { self.busca.clone() };
        let cor = if self.busca.is_empty() { pal.texto_dim } else { pal.texto };
        d.texto_linha(&t, campo.x + 10.0, campo.y + 17.0, campo.w - 20.0, 12.5, false, cor, Alinhar::Esquerda);
        self.botoes.push((campo, "busca".into()));

        // main
        let estado = self.estado.lock().unwrap().clone_info();
        let mx = 236.0;
        let mw = w - mx - 24.0;
        if estado.carregando && estado.previsao.is_none() {
            d.texto_linha("Buscando o tempo…", mx, 120.0, mw, 16.0, false, pal.texto_dim, Alinhar::Centro);
        } else if let Some(p) = &estado.previsao {
            let (txt, emoji) = codigo_texto(p.codigo);
            d.texto_linha(&p.cidade, mx, 56.0, mw, 22.0, true, pal.texto, Alinhar::Centro);
            d.texto_linha(&format!("{:.0}°", p.temp), mx, 150.0, mw, 72.0, false, pal.texto, Alinhar::Centro);
            d.texto_linha(&format!("{emoji}  {txt}"), mx, 196.0, mw, 16.0, false, pal.texto, Alinhar::Centro);
            d.texto_linha(&format!("Umidade {}%   •   Vento {:.0} km/h", p.umidade, p.vento), mx, 224.0, mw, 13.0, false, pal.texto_dim, Alinhar::Centro);
            // 7 day row
            let n = p.dias.len().min(7) as f32;
            if n > 0.0 {
                let cw = mw / n;
                for (i, (mx_t, mn_t, code)) in p.dias.iter().take(7).enumerate() {
                    let x = mx + cw * i as f32;
                    d.texto_linha(&format!("{:.0}°", mx_t), x, 290.0, cw, 15.0, true, pal.texto, Alinhar::Centro);
                    let (_, em) = codigo_texto(*code);
                    d.texto_linha(em, x, 316.0, cw, 20.0, false, pal.texto, Alinhar::Centro);
                    d.texto_linha(&format!("{:.0}°", mn_t), x, 340.0, cw, 13.0, false, pal.texto_dim, Alinhar::Centro);
                }
            }
        } else if let Some(e) = &estado.erro {
            d.texto_linha(e, mx, 150.0, mw, 14.0, false, (0.92, 0.30, 0.25, 1.0), Alinhar::Centro);
        }
        if estado.carregando && estado.previsao.is_some() {
            d.texto_linha("atualizando…", mx, 380.0, mw, 11.0, false, pal.texto_dim, Alinhar::Centro);
        }
        let _ = h;
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                if let Some(i) = a.strip_prefix("cid:").and_then(|s| s.parse::<usize>().ok()) {
                    self.selecionar(i);
                } else if a == "busca" {
                    self.buscando = true;
                }
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if self.buscando && c >= ' ' {
            self.busca.push(c);
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 if self.buscando => {
                self.busca.pop();
            }
            0x0D if self.buscando => self.pesquisar(),
            0x1B => self.buscando = false,
            _ => {}
        }
    }
    fn temporizador(&mut self) {}
    fn quer_temporizador(&self) -> bool {
        true
    }
}

trait CloneInfo {
    fn clone_info(&self) -> EstadoRede;
}
impl CloneInfo for EstadoRede {
    fn clone_info(&self) -> EstadoRede {
        EstadoRede { previsao: self.previsao.clone(), carregando: self.carregando, erro: self.erro.clone() }
    }
}

fn main() {
    std::process::exit(rodar("Tempo", "LarpMacWeather", 820.0, 420.0, App::novo()));
}
