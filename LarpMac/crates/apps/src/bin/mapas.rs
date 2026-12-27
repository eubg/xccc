#![windows_subsystem = "windows"]
//! Mapas — OpenStreetMap tile viewer: pan (drag or arrows), zoom buttons
//! and keys, search by place name (Nominatim), double-click zoom in.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};
use larpmac_comum::win::rede;

type TileCache = Arc<Mutex<HashMap<(i32, i32, i32), Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>>>>;

struct App {
    lat: f64,
    lon: f64,
    zoom: i32,
    botoes: Vec<(Retangulo, String)>,
    cache: TileCache,
    em_voo: Arc<Mutex<Vec<(i32, i32, i32)>>>,
    arrastando: Option<(f32, f32, f64, f64)>,
    busca: String,
    focando_busca: bool,
    procurando: bool,
    rt: Option<windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget>,
    resultado_busca: Arc<Mutex<Option<(f64, f64)>>>,
}

fn tile_de(lat: f64, lon: f64, z: i32) -> (f64, f64) {
    let n = 2f64.powi(z);
    let x = (lon + 180.0) / 360.0 * n;
    let latr = lat.to_radians();
    let y = (1.0 - (latr.tan() + 1.0 / latr.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    (x, y)
}

fn latlon_de_tile_f(x: f64, y: f64, z: i32) -> (f64, f64) {
    let n = 2f64.powi(z);
    let lon = x / n * 360.0 - 180.0;
    let latr = (std::f64::consts::PI * (1.0 - 2.0 * y / n)).tan().sinh().atan();
    (latr.to_degrees(), lon)
}

impl App {
    fn novo() -> App {
        App {
            lat: 53.7960,
            lon: -1.7594,
            zoom: 10,
            botoes: Vec::new(),
            cache: Arc::new(Mutex::new(HashMap::new())),
            em_voo: Arc::new(Mutex::new(Vec::new())),
            arrastando: None,
            busca: String::new(),
            focando_busca: false,
            procurando: false,
            rt: None,
            resultado_busca: Arc::new(Mutex::new(None)),
        }
    }
    fn baixar(&mut self, tx: i32, ty: i32) {
        let z = self.zoom;
        let chave = (tx, ty, z);
        {
            let voo = self.em_voo.lock().unwrap();
            if voo.contains(&chave) {
                return;
            }
        }
        {
            let c = self.cache.lock().unwrap();
            if c.contains_key(&chave) {
                return;
            }
        }
        self.em_voo.lock().unwrap().push(chave);
        let url = format!("https://tile.openstreetmap.org/{z}/{tx}/{ty}.png");
        let cache = self.cache.clone();
        let em_voo = self.em_voo.clone();
        std::thread::spawn(move || {
            let bmp_bytes: Option<Vec<u8>> = rede::http_get_binario(&url);
            let dec: Option<(u32, u32, Vec<u8>)> = bmp_bytes.as_ref().and_then(|b| larpmac_comum::win::imagem::decodificar_bytes(b));
            // store decoded pixels in a holding cache keyed the same; the
            // D2D bitmap is created on the UI thread in desenhar via a
            // pixel side-cache. We reuse `cache` only for the final bitmap,
            // so keep pixels in a thread-local transfer through a static.
            if let Some((w, h, px)) = dec {
                let mut g = pixels().lock().unwrap();
                g.insert(chave, (w, h, px));
            }
            cache.lock().unwrap().insert(chave, None); // mark done-decoding, bitmap later
            em_voo.lock().unwrap().retain(|c| c != &chave);
        });
    }
    fn mover_por_px(&mut self, dx_px: f64, dy_px: f64) {
        let (tx, ty) = tile_de(self.lat, self.lon, self.zoom);
        let esc = 256.0f64;
        let ntx = tx - dx_px / esc;
        let nty = ty - dy_px / esc;
        let (lat, lon) = latlon_de_tile_f(ntx, nty, self.zoom);
        self.lat = lat.clamp(-85.0, 85.0);
        self.lon = lon;
    }
    fn pesquisar(&mut self) {
        let q = self.busca.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.procurando = true;
        let url = format!("https://nominatim.openstreetmap.org/search?format=json&limit=1&q={}", url_escape(&q));
        // fire and poll via timer in temporizador through a shared cell
        let celula = self.resultado_busca.clone();
        std::thread::spawn(move || {
            if let Some(json) = rede::http_get_texto(&url) {
                let lat = extrair_numero(&json, "lat");
                let lon = extrair_numero(&json, "lon");
                if let (Some(lat), Some(lon)) = (lat, lon) {
                    *celula.lock().unwrap() = Some((lat, lon));
                    return;
                }
            }
            *celula.lock().unwrap() = Some((f64::NAN, f64::NAN));
        });
        self.focando_busca = false;
    }
}

fn pixels() -> &'static Mutex<HashMap<(i32, i32, i32), (u32, u32, Vec<u8>)>> {
    static P: std::sync::OnceLock<Mutex<HashMap<(i32, i32, i32), (u32, u32, Vec<u8>)>>> = std::sync::OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

fn extrair_numero(json: &str, chave: &str) -> Option<f64> {
    let padrao = format!("\"{chave}\":\"");
    let i = json.find(&padrao)? + padrao.len();
    let resto = &json[i..];
    let fim = resto.find('"')?;
    resto[..fim].parse().ok()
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
        self.rt = Some(d.rt.clone());
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        let (ctx, cty) = tile_de(self.lat, self.lon, self.zoom);
        let esc: f64 = 256.0;
        let x0 = (ctx * esc - w as f64 / 2.0).floor();
        let y0 = (cty * esc - h as f64 / 2.0).floor();
        let tx0 = (x0 / esc) as i32;
        let ty0 = (y0 / esc) as i32;
        let tx1 = ((x0 + w as f64) / esc).ceil() as i32;
        let ty1 = ((y0 + h as f64) / esc).ceil() as i32;
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                let (lat, lon) = latlon_de_tile_f(tx as f64, ty as f64, self.zoom);
                let _ = (lat, lon);
                let nx = tx as f64 * esc - x0;
                let ny = ty as f64 * esc - y0;
                let dest = Retangulo::novo(nx as f32, ny as f32, esc as f32, esc as f32);
                let chave = (tx, ty, self.zoom);
                // bitmap cache on UI thread (D2D objects are UI-thread-bound here)
                let tem = self.cache.lock().unwrap().contains_key(&chave);
                if tem {
                    if let Some(bmp) = self.cache.lock().unwrap().get(&chave).cloned().flatten() {
                        unsafe {
                            let _ = d.rt.DrawBitmap(&bmp, Some(&larpmac_comum::win::desenho::rect_d2d(dest)), 1.0, larpmac_comum::win::desenho::interp_linear(), None);
                        }
                        continue;
                    }
                    // pixels ready? create bitmap now
                    let pix = pixels().lock().unwrap().remove(&chave);
                    if let Some((pw, ph, px)) = pix {
                        if let Some(bmp) = larpmac_comum::win::imagem::bitmap_de_pixels(&*d.rt, pw, ph, &px) {
                            self.cache.lock().unwrap().insert(chave, Some(bmp.clone()));
                            unsafe {
                                let _ = d.rt.DrawBitmap(&bmp, Some(&larpmac_comum::win::desenho::rect_d2d(dest)), 1.0, larpmac_comum::win::desenho::interp_linear(), None);
                            }
                            continue;
                        }
                    }
                }
                self.baixar(tx, ty);
                d.retangulo(dest, 0.0, (0.75, 0.78, 0.72, 0.9));
            }
        }
        // subtle vignette top bar for search
        let barra = Retangulo::novo(12.0, 12.0, 400.0, 40.0);
        d.vidro(barra, 12.0);
        let t = if self.busca.is_empty() { "Buscar lugar…".to_string() } else { self.busca.clone() };
        let cor = if self.busca.is_empty() { pal.texto_dim } else { pal.texto };
        d.texto_linha(&t, barra.x + 14.0, barra.y + 20.0, barra.w - 28.0, 13.5, false, cor, Alinhar::Esquerda);
        self.botoes.push((barra, "busca".into()));
        // zoom controls
        let mais = Retangulo::novo(w - 60.0, 14.0, 44.0, 44.0);
        d.vidro(mais, 12.0);
        d.texto_linha("+", mais.x, mais.y + 22.0, mais.w, 20.0, true, pal.texto, Alinhar::Centro);
        self.botoes.push((mais, "mais".into()));
        let menos = Retangulo::novo(w - 60.0, 66.0, 44.0, 44.0);
        d.vidro(menos, 12.0);
        d.texto_linha("−", menos.x, menos.y + 22.0, menos.w, 20.0, true, pal.texto, Alinhar::Centro);
        self.botoes.push((menos, "menos".into()));
        // center pin + coords
        let pinx = w / 2.0;
        let piny = h / 2.0;
        if let Ok(br) = larpmac_comum::win::desenho::pincel_solido(d.rt, &larpmac_comum::win::desenho::cor((0.92, 0.25, 0.20, 1.0))) {
            unsafe {
                use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
                let _ = d.rt.DrawLine(D2D_POINT_2F { x: pinx, y: piny - 10.0 }, D2D_POINT_2F { x: pinx, y: piny + 6.0 }, &br, 2.5, None);
            }
        }
        d.circulo(pinx, piny - 8.0, 8.0, (0.92, 0.25, 0.20, 1.0));
        d.texto_linha(&format!("{:.4}, {:.4} • zoom {}", self.lat, self.lon, self.zoom), 14.0, h - 16.0, 340.0, 12.0, false, pal.texto_dim, Alinhar::Esquerda);
        if self.procurando {
            d.texto_linha("Buscando…", 14.0, 60.0, 200.0, 12.0, false, pal.texto_dim, Alinhar::Esquerda);
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "mais" => self.zoom = (self.zoom + 1).min(19),
                    "menos" => self.zoom = (self.zoom - 1).max(1),
                    "busca" => self.focando_busca = true,
                    _ => {}
                }
                return;
            }
        }
        self.arrastando = Some((x, y, self.lat, self.lon));
    }
    fn mover(&mut self, x: f32, y: f32) {
        if let Some((sx, sy, lat0, lon0)) = self.arrastando {
            let dx = (x - sx) as f64;
            let dy = (y - sy) as f64;
            self.lat = lat0;
            self.lon = lon0;
            self.mover_por_px(dx, dy);
        }
    }
    fn temporizador(&mut self) {
        // drag end detection
        unsafe {
            let down = windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x01) as u16 & 0x8000 != 0;
            if !down && self.arrastando.is_some() {
                self.arrastando = None;
            }
        }
        if let Some((lat, lon)) = self.resultado_busca.lock().unwrap().take() {
            self.procurando = false;
            if lat.is_finite() {
                self.lat = lat;
                self.lon = lon;
                self.zoom = 13;
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        any_search_pending(self)
    }
    fn caractere(&mut self, c: char) {
        if self.focando_busca && c >= ' ' {
            self.busca.push(c);
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 if self.focando_busca => {
                self.busca.pop();
            }
            0x0D if self.focando_busca => self.pesquisar(),
            0x1B => self.focando_busca = false,
            0x6B => self.zoom = (self.zoom + 1).min(19), // +
            0x6D => self.zoom = (self.zoom - 1).max(1), // -
            0x25 => self.mover_por_px(60.0, 0.0),
            0x27 => self.mover_por_px(-60.0, 0.0),
            0x26 => self.mover_por_px(0.0, 60.0),
            0x28 => self.mover_por_px(0.0, -60.0),
            _ => {}
        }
    }
    fn clique_direito(&mut self, x: f32, y: f32) {
        // zoom out
        self.zoom = (self.zoom - 1).max(1);
        let _ = (x, y);
    }
}

fn any_search_pending(_a: &App) -> bool {
    true
}

fn main() {
    std::process::exit(rodar("Mapas", "LarpMacMaps", 1024.0, 680.0, App::novo()));
}
