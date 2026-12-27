//! Panels: Spotlight, Launchpad, Notification Center, clipboard history and
//! the Alt+Tab app switcher. Control Center lives in `central`, Mission
//! Control in `missao`. All panel windows are created once, hidden, and
//! shown on demand; the glass backdrop is captured live before showing
//! (`capturar_fundo_painel` in main).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetSystemMetrics, GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow,
    GWLP_USERDATA, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, WINDOW_EX_STYLE, WINDOW_STYLE, WS_EX_TOPMOST,
    WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::{self, Alinhar};

use crate::apps_lista::{self, AppLista, JanelaTopo};
use crate::{com, com_pintura, dir_bin, fechar_paineis, invalidar, rect_cliente, Estado, Painel};

pub const PAINEL_CLASS: &str = "LarpMacPainel";

#[derive(Default)]
pub struct SpotState {
    pub texto: String,
    pub sel: usize,
}

#[derive(Default)]
pub struct TrocaState {
    pub janelas: Vec<JanelaTopo>,
    pub sel: usize,
}

#[derive(Clone)]
pub enum SpotItem {
    App(AppLista),
    Arquivo(PathBuf),
    Web(String),
    Acao(String, String), // (rótulo, comando)
}

fn kind_idx(k: Painel) -> isize {
    match k {
        Painel::Spotlight => 1,
        Painel::Launchpad => 2,
        Painel::Missao => 3,
        Painel::Central => 4,
        Painel::Notificacoes => 5,
        Painel::Copiados => 6,
        Painel::Troca => 7,
    }
}
fn kind_of(i: isize) -> Option<Painel> {
    Some(match i {
        1 => Painel::Spotlight,
        2 => Painel::Launchpad,
        3 => Painel::Missao,
        4 => Painel::Central,
        5 => Painel::Notificacoes,
        6 => Painel::Copiados,
        7 => Painel::Troca,
        _ => return None,
    })
}

fn tela_px() -> (i32, i32) {
    ((unsafe { GetSystemMetrics(SM_CXSCREEN) }).max(1), (unsafe { GetSystemMetrics(SM_CYSCREEN) }).max(1))
}

fn tamanho_painel(k: Painel, esp: f32) -> (i32, i32, i32, i32) {
    // (x,y,w,h) physical px
    let (sw, sh) = tela_px();
    let dp = |v: f32| (v * esp) as i32;
    match k {
        Painel::Spotlight => {
            let w = dp(680.0);
            ( (sw - w) / 2, dp(64.0) + dp(30.0), w, dp(340.0) )
        }
        Painel::Launchpad | Painel::Missao => (0, 0, sw, sh),
        Painel::Central => {
            let w = dp(384.0);
            (sw - w - dp(10.0), dp(38.0), w, dp(540.0))
        }
        Painel::Notificacoes => {
            let w = dp(384.0);
            (sw - w - dp(10.0), dp(38.0), w, dp(600.0))
        }
        Painel::Copiados => {
            let w = dp(384.0);
            (sw - w - dp(10.0), dp(38.0), w, dp(500.0))
        }
        Painel::Troca => {
            let w = dp(620.0);
            let h = dp(150.0);
            ((sw - w) / 2, (sh - h) / 2, w, h)
        }
    }
}

/// Create (once) and return the window for a panel kind.
pub fn obter_painel(k: Painel) -> HWND {
    if let Some(h) = com(|st| st.paineis.get(&k).copied()) {
        if !h.0.is_null() {
            return h;
        }
    }
    let esp = com(|st| st.escala);
    crate::criar_classe(PAINEL_CLASS, Some(proc_painel));
    let (x, y, w, h) = tamanho_painel(k, esp);
    let classe: Vec<u16> = PAINEL_CLASS.encode_utf16().chain([0]).collect();
    let titulo: Vec<u16> = "LarpMacPainel".encode_utf16().chain([0]).collect();
    let est = WINDOW_STYLE(WS_POPUP.0);
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0),
            windows::core::PCWSTR(classe.as_ptr()),
            windows::core::PCWSTR(titulo.as_ptr()),
            est,
            x, y, w, h,
            None, None,
            unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default() },
            None,
        )
    };
    let hwnd = match hwnd {
        Ok(hh) => hh,
        Err(_) => return HWND::default(),
    };
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, kind_idx(k));
    }
    com(|st| {
        st.paineis.insert(k, hwnd);
        if k == Painel::Missao {
            // thumbnails refresh when shown (missao::ao_abrir)
        }
    });
    // backdrop material (DWM acrylic/mica behind our D2D glass)
    larpmac_comum::win::dwm::aplicar_backdrop(hwnd, larpmac_comum::win::dwm::Backdrop::Acrilico, com(|st| st.ajustes.escuro), true);
    let _ = WS_VISIBLE;
    hwnd
}

fn kind_do(hwnd: HWND) -> Option<Painel> {
    let v = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    kind_of(v)
}

// ---------------------------------------------------------------- spotlight

fn buscar_spot(st: &Estado, consulta: &str) -> Vec<SpotItem> {
    let q = consulta.trim().to_lowercase();
    let mut out: Vec<SpotItem> = Vec::new();
    if q.is_empty() {
        return out;
    }
    // apps first
    for a in &st.apps_cache {
        if a.nome.to_lowercase().contains(&q) {
            out.push(SpotItem::App(a.clone()));
            if out.len() >= 6 {
                break;
            }
        }
    }
    // files in the usual places (one level, name match)
    if out.len() < 8 {
        let user = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        for sub in ["Desktop", "Documents", "Downloads", "Pictures"] {
            let dir = Path::new(&user).join(sub);
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let nome = p.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    if nome.contains(&q) {
                        out.push(SpotItem::Arquivo(p));
                        if out.len() >= 8 {
                            break;
                        }
                    }
                }
            }
            if out.len() >= 8 {
                break;
            }
        }
    }
    // quick actions
    let acoes: &[(&str, &str)] = &[
        ("Abrir o Finder", "finder"),
        ("Abrir os Ajustes do Sistema", "ajustes"),
        ("Reiniciar o shell do LarpMac", "reiniciar"),
        ("Voltar para o Windows", "sair"),
        ("Captura de tela", "captura"),
        ("Mission Control", "missao"),
        ("Launchpad", "launchpad"),
        ("Esvaziar a Lixeira", "lixeira"),
    ];
    for (rot, cmd) in acoes {
        if rot.to_lowercase().contains(&q) {
            out.push(SpotItem::Acao(rot.to_string(), cmd.to_string()));
        }
    }
    // web fallback
    out.push(SpotItem::Web(consulta.trim().to_string()));
    let _ = &st;
    out
}

fn executar_spot(item: &SpotItem) {
    match item {
        SpotItem::App(a) => {
            let _ = apps_lista::lancar_caminho(&a.caminho);
            if a.caminho.to_string_lossy().to_ascii_lowercase().starts_with("larpmac") {
                // already launched
            }
        }
        SpotItem::Arquivo(p) => {
            mesa_abrir(p);
        }
        SpotItem::Web(q) => {
            let url = if q.starts_with("http") {
                q.clone()
            } else {
                format!("https://www.google.com/search?q={}", url_escape(q))
            };
            let exe = dir_bin().join(larpmac_comum::nomes::SAFARI_EXE);
            if exe.is_file() {
                crate::mesa::lancar_com_args(&exe, &url);
            } else {
                let _ = apps_lista::abrir_url(&url);
            }
        }
        SpotItem::Acao(rot, cmd) => {
            let _ = rot;
            acao_comando(cmd);
        }
    }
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

pub fn mesa_abrir(p: &Path) {
    if p.is_dir() {
        let f = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
        crate::mesa::lancar_com_args(&f, &p.to_string_lossy());
    } else {
        let _ = apps_lista::lancar_caminho(p);
    }
}

pub fn acao_comando(cmd: &str) {
    let bin = dir_bin();
    match cmd {
        "finder" => {
            let _ = apps_lista::lancar_caminho(&bin.join(larpmac_comum::nomes::FINDER_EXE));
        }
        "ajustes" => {
            let _ = apps_lista::lancar_caminho(&bin.join(larpmac_comum::nomes::SETTINGS_EXE));
        }
        "reiniciar" => {
            let pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
            crate::mesa::lancar_com_args(&bin.join(larpmac_comum::nomes::SHELL_EXE), &format!("--esperar-pid {pid}"));
            crate::pedir_saida(false);
        }
        "sair" => crate::pedir_saida(true),
        "captura" => {
            let _ = apps_lista::lancar_caminho(&bin.join(larpmac_comum::nomes::SCREENSHOT_EXE));
        }
        "missao" => crate::mostrar_painel(Painel::Missao),
        "launchpad" => crate::mostrar_painel(Painel::Launchpad),
        "lixeira" => {
            unsafe {
                let _ = windows::Win32::UI::Shell::SHEmptyRecycleBinW(HWND::default(), windows::core::PCWSTR::null(), 0x1 | 0x2);
            }
            crate::notificar("Finder", "Lixeira", "A Lixeira foi esvaziada.");
        }
        _ => {}
    }
}

fn pintar_spot(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let pal = st.paleta();
    crate::vidro_painel(rt, st, hwnd, Painel::Spotlight, 26.0 * st.escala);
    let _ = &pal;
    let conteudo = crate::rect_painel_conteudo(hwnd, st.escala);
    let esc = st.escala;
    let consulta = st.spot.texto.clone();
    let itens = buscar_spot(st, &consulta);
    // search field
    let campo = Retangulo::novo(conteudo.x + 18.0 * esc, conteudo.y + 14.0 * esc, conteudo.w - 36.0 * esc, 40.0 * esc);
    crate::desenhar_lupa(rt, campo.x + 18.0 * esc, campo.y + 20.0 * esc, esc);
    let mostrar = if consulta.is_empty() { "Spotlight".to_string() } else { consulta.clone() };
    let cor = if consulta.is_empty() { pal.texto_dim } else { pal.texto };
    desenho::desenhar_texto(rt, &mostrar, Retangulo::novo(campo.x + 40.0 * esc, campo.y, campo.w - 44.0 * esc, campo.h), 22.0 * esc, false, cor, Alinhar::Esquerda);
    // caret block
    if !consulta.is_empty() {
        // (caret position approximation)
    }
    let mut y = campo.y + campo.h + 10.0 * esc;
    let alt_linha = 52.0 * esc;
    if itens.is_empty() {
        desenho::desenhar_texto_linha(rt, "Digite para buscar aplicativos, arquivos e ações…", conteudo.x + 20.0 * esc, y + alt_linha / 2.0, conteudo.w - 40.0 * esc, 14.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        return;
    }
    if st.spot.sel >= itens.len() {
        st.spot.sel = 0;
    }
    for (i, item) in itens.iter().enumerate() {
        let linha = Retangulo::novo(conteudo.x + 10.0 * esc, y, conteudo.w - 20.0 * esc, alt_linha - 4.0 * esc);
        if i == st.spot.sel {
            desenho::desenhar_vidro(rt, linha, 12.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        }
        let (rotulo, caminho_icone, detalhe) = match item {
            SpotItem::App(a) => (a.nome.clone(), a.caminho.to_string_lossy().into_owned(), "Aplicativo".to_string()),
            SpotItem::Arquivo(p) => (
                p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                p.to_string_lossy().into_owned(),
                p.parent().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            ),
            SpotItem::Web(q) => (format!("Buscar na web: {q}"), String::new(), "Safari".to_string()),
            SpotItem::Acao(r, _) => (r.clone(), String::new(), "Ação".to_string()),
        };
        if !caminho_icone.is_empty() {
            if let Some(bmp) = larpmac_comum::win::icone::bitmap_do_arquivo(rt, &caminho_icone, false) {
                let dest = desenho::rect_d2d(Retangulo::novo(linha.x + 10.0 * esc, linha.y + 5.0 * esc, 36.0 * esc, 36.0 * esc));
                unsafe {
                    let _ = rt.DrawBitmap(&bmp, Some(&dest), 1.0, desenho::interp_linear(), None);
                }
            }
        } else {
            desenho::desenhar_circulo(rt, linha.x + 28.0 * esc, linha.y + 24.0 * esc, 11.0 * esc, pal.texto_dim);
        }
        desenho::desenhar_texto_linha(rt, &rotulo, linha.x + 56.0 * esc, linha.y + 20.0 * esc, linha.w - 66.0 * esc, 15.0 * esc, i == st.spot.sel, pal.texto, Alinhar::Esquerda);
        if !detalhe.is_empty() {
            desenho::desenhar_texto_linha(rt, &detalhe, linha.x + 56.0 * esc, linha.y + 38.0 * esc, linha.w - 66.0 * esc, 11.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        }
        y += alt_linha;
    }
}

// ---------------------------------------------------------------- launchpad

thread_local! {
    static ICONES_CACHE: RefCell<HashMap<String, Option<ID2D1Bitmap>>> = RefCell::new(HashMap::new());
}

fn icone_cached(rt: &ID2D1RenderTarget, caminho: &str) -> Option<ID2D1Bitmap> {
    let hit = ICONES_CACHE.with(|c| c.borrow().get(caminho).cloned().flatten());
    if let Some(b) = hit {
        return Some(b);
    }
    let bmp = larpmac_comum::win::icone::bitmap_do_arquivo(rt, caminho, true);
    ICONES_CACHE.with(|c| {
        c.borrow_mut().insert(caminho.to_string(), bmp.clone());
    });
    bmp
}

fn pintar_launchpad(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let pal = st.paleta();
    let esc = st.escala;
    let (w, h) = rect_cliente(hwnd);
    // dimmed blur backdrop: captured fundo if present else translucent dark
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor((0.08, 0.08, 0.12, 0.55))) {
            let _ = rt.FillRectangle(&desenho::rect_d2d(Retangulo::novo(0.0, 0.0, w as f32, h as f32)), &br);
        }
    }
    // search field top center
    let busca = st.launch_busca.clone();
    let fw = 300.0 * esc;
    let fx = (w as f32 - fw) / 2.0;
    let fy = 44.0 * esc;
    let campo = Retangulo::novo(fx, fy, fw, 34.0 * esc);
    desenho::desenhar_vidro(rt, campo, 17.0 * esc, &pal, st.ajustes.vidro_contorno * 0.6, None, None, st.ajustes.escuro);
    crate::desenhar_lupa(rt, campo.x + 14.0 * esc, campo.y + 17.0 * esc, esc * 0.8);
    let texto = if busca.is_empty() { "Buscar".to_string() } else { busca.clone() };
    let cor = if busca.is_empty() { pal.texto_dim } else { pal.texto };
    desenho::desenhar_texto(rt, &texto, Retangulo::novo(campo.x + 32.0 * esc, campo.y + 4.0 * esc, campo.w - 40.0 * esc, campo.h - 8.0 * esc), 15.0 * esc, false, cor, Alinhar::Esquerda);
    // grid
    let q = busca.to_lowercase();
    let apps: Vec<AppLista> = st.apps_cache.iter().filter(|a| q.is_empty() || a.nome.to_lowercase().contains(&q)).cloned().collect();
    let cols = 8usize;
    let tile_w = 120.0 * esc;
    let tile_h = 128.0 * esc;
    let grid_w = cols as f32 * tile_w;
    let x0 = ((w as f32) - grid_w) / 2.0;
    let y0 = fy + 70.0 * esc;
    for (i, app) in apps.iter().enumerate() {
        let col = (i % cols) as f32;
        let row = (i / cols) as f32;
        let tx = x0 + col * tile_w;
        let ty = y0 + row * tile_h;
        let tam = 64.0 * esc;
        let ix = tx + (tile_w - tam) / 2.0;
        if let Some(bmp) = icone_cached(rt, &app.caminho.to_string_lossy()) {
            let dest = desenho::rect_d2d(Retangulo::novo(ix, ty, tam, tam));
            let _ = unsafe { rt.DrawBitmap(&bmp, Some(&dest), 1.0, desenho::interp_linear(), None) };
        } else {
            desenho::desenhar_circulo(rt, tx + tile_w / 2.0, ty + tam / 2.0, tam / 2.0, pal.acento);
            let inicial: String = app.nome.chars().take(1).collect();
            desenho::desenhar_texto(rt, &inicial, Retangulo::novo(tx, ty, tile_w, tam), 26.0 * esc, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        }
        desenho::desenhar_texto_linha(rt, &app.nome, tx, ty + tam + 16.0 * esc, tile_w, 13.0 * esc, false, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
        // store hit by abusing spot sel? use dedicated map below
        st.launch_hits.push((Retangulo::novo(tx, ty, tile_w, tile_h), app.caminho.clone()));
    }
}

// ---------------------------------------------------------------- notificações

fn pintar_notificacoes(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let pal = st.paleta();
    crate::vidro_painel(rt, st, hwnd, Painel::Notificacoes, 26.0 * st.escala);
    let conteudo = crate::rect_painel_conteudo(hwnd, st.escala);
    let esc = st.escala;
    let mut y = conteudo.y + 16.0 * esc;
    // date header
    desenho::desenhar_texto_linha(rt, &crate::data_extenso(), conteudo.x + 4.0 * esc, y + 12.0 * esc, conteudo.w - 8.0 * esc, 16.0 * esc, true, pal.texto, Alinhar::Esquerda);
    y += 40.0 * esc;
    // widgets row: battery + weather shortcut
    let pct = crate::porcentagem_bateria();
    let w1 = Retangulo::novo(conteudo.x, y, (conteudo.w - 10.0 * esc) / 2.0, 64.0 * esc);
    let w2 = Retangulo::novo(conteudo.x + (conteudo.w - 10.0 * esc) / 2.0 + 10.0 * esc, y, (conteudo.w - 10.0 * esc) / 2.0, 64.0 * esc);
    for (r, t1, t2) in [
        (w1, format!("Bateria  {pct}%"), if crate::na_rede_electrica() { "Na tomada".into() } else { "Bateria".into() }),
        (w2, "Tempo".to_string(), "Abrir o app Tempo".to_string()),
    ] {
        desenho::desenhar_vidro(rt, r, 16.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        desenho::desenhar_texto_linha(rt, &t1, r.x + 14.0 * esc, r.y + 24.0 * esc, r.w - 28.0 * esc, 15.0 * esc, true, pal.texto, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, &t2, r.x + 14.0 * esc, r.y + 44.0 * esc, r.w - 28.0 * esc, 12.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
    }
    st.notif_widget_tempo = Some(w2);
    y += 80.0 * esc;
    desenho::desenhar_texto_linha(rt, "Notificações", conteudo.x + 4.0 * esc, y + 10.0 * esc, conteudo.w - 8.0 * esc, 15.0 * esc, true, pal.texto, Alinhar::Esquerda);
    if !st.notificacoes.is_empty() {
        let limpar = Retangulo::novo(conteudo.x + conteudo.w - 96.0 * esc, y - 4.0 * esc, 92.0 * esc, 26.0 * esc);
        st.notif_limpar = Some(limpar);
        desenho::desenhar_texto_linha(rt, "Limpar tudo", limpar.x, limpar.y + 13.0 * esc, limpar.w, 12.0 * esc, false, pal.acento, Alinhar::Centro);
    }
    y += 34.0 * esc;
    let mut visiveis = 0usize;
    for n in st.notificacoes.clone().iter() {
        let caixa = Retangulo::novo(conteudo.x, y, conteudo.w, 72.0 * esc);
        desenho::desenhar_vidro(rt, caixa, 16.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        desenho::desenhar_texto_linha(rt, &n.app, caixa.x + 14.0 * esc, caixa.y + 16.0 * esc, caixa.w - 28.0 * esc, 11.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, &n.titulo, caixa.x + 14.0 * esc, caixa.y + 34.0 * esc, caixa.w - 28.0 * esc, 14.0 * esc, true, pal.texto, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, &n.corpo, caixa.x + 14.0 * esc, caixa.y + 54.0 * esc, caixa.w - 28.0 * esc, 12.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        y += 80.0 * esc;
        visiveis += 1;
        if visiveis >= 6 {
            break;
        }
    }
    if st.notificacoes.is_empty() {
        desenho::desenhar_texto_linha(rt, "Nenhuma notificação", conteudo.x, y + 30.0 * esc, conteudo.w, 13.0 * esc, false, pal.texto_dim, Alinhar::Centro);
    }
}

// ---------------------------------------------------------------- copiados

fn pintar_copiados(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let pal = st.paleta();
    crate::vidro_painel(rt, st, hwnd, Painel::Copiados, 26.0 * st.escala);
    let conteudo = crate::rect_painel_conteudo(hwnd, st.escala);
    let esc = st.escala;
    let mut y = conteudo.y + 16.0 * esc;
    desenho::desenhar_texto_linha(rt, "Histórico da Área de Transferência", conteudo.x + 4.0 * esc, y + 12.0 * esc, conteudo.w - 8.0 * esc, 16.0 * esc, true, pal.texto, Alinhar::Esquerda);
    y += 40.0 * esc;
    st.copiados_hits.clear();
    if st.copiados.is_empty() {
        desenho::desenhar_texto_linha(rt, "Copie algo (Ctrl+C) para ele aparecer aqui.", conteudo.x, y + 24.0 * esc, conteudo.w, 13.0 * esc, false, pal.texto_dim, Alinhar::Centro);
        return;
    }
    for (i, t) in st.copiados.clone().iter().enumerate() {
        let caixa = Retangulo::novo(conteudo.x, y, conteudo.w, 58.0 * esc);
        if i == 0 {
            desenho::desenhar_vidro(rt, caixa, 14.0 * esc, &pal, 0.0, None, None, st.ajustes.escuro);
        }
        let rotulo: String = t.chars().take(90).collect();
        desenho::desenhar_texto(rt, &rotulo, Retangulo::novo(caixa.x + 14.0 * esc, caixa.y + 8.0 * esc, caixa.w - 28.0 * esc, caixa.h - 16.0 * esc), 13.0 * esc, false, pal.texto, Alinhar::Esquerda);
        st.copiados_hits.push((caixa, i));
        y += 64.0 * esc;
        if i >= 7 {
            break;
        }
    }
}

// ---------------------------------------------------------------- trocador (Alt+Tab)

fn pintar_troca(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let pal = st.paleta();
    crate::vidro_painel(rt, st, hwnd, Painel::Troca, 24.0 * st.escala);
    let conteudo = crate::rect_painel_conteudo(hwnd, st.escala);
    let esc = st.escala;
    let itens = &st.troca.janelas;
    if itens.is_empty() {
        return;
    }
    let n = itens.len() as f32;
    let tile_w = (conteudo.w - 20.0 * esc) / n.max(1.0);
    let tam = 56.0 * esc;
    for (i, j) in itens.iter().enumerate() {
        let cx = conteudo.x + 10.0 * esc + tile_w * (i as f32) + tile_w / 2.0;
        if i == st.troca.sel {
            let sel = Retangulo::novo(cx - tile_w / 2.0 + 3.0 * esc, conteudo.y + 8.0 * esc, tile_w - 6.0 * esc, conteudo.h - 16.0 * esc);
            desenho::desenhar_vidro(rt, sel, 16.0 * esc, &pal, st.ajustes.vidro_contorno, None, None, st.ajustes.escuro);
        }
        if let Some(bmp) = icone_cached(rt, &j.exe) {
            let dest = desenho::rect_d2d(Retangulo::novo(cx - tam / 2.0, conteudo.y + 14.0 * esc, tam, tam));
            let _ = unsafe { rt.DrawBitmap(&bmp, Some(&dest), 1.0, desenho::interp_linear(), None) };
        } else {
            desenho::desenhar_circulo(rt, cx, conteudo.y + 14.0 * esc + tam / 2.0, tam / 2.0, pal.acento);
        }
        let titulo: String = j.titulo.chars().take(18).collect();
        desenho::desenhar_texto_linha(rt, &titulo, cx - tile_w / 2.0, conteudo.y + 14.0 * esc + tam + 20.0 * esc, tile_w, 12.0 * esc, i == st.troca.sel, pal.texto, Alinhar::Centro);
    }
}

/// Snapshot the top-level windows for the switcher (called on Alt+Tab down).
pub fn abrir_troca() {
    let janelas = apps_lista::janelas_topo();
    com(|st| {
        st.troca.janelas = janelas;
        st.troca.sel = if st.troca.janelas.len() > 1 { 1 } else { 0 };
    });
    crate::mostrar_painel(Painel::Troca);
}

pub fn confirmar_troca() {
    let alvo = com(|st| st.troca.janelas.get(st.troca.sel).map(|j| j.hwnd));
    fechar_paineis(None);
    if let Some(h) = alvo {
        apps_lista::focar_janela(h);
    }
}

// ---------------------------------------------------------------- proc

unsafe extern "system" fn proc_painel(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_PAINT => {
            let Some(k) = kind_do(hwnd) else { return DefWindowProcW(hwnd, msg, w, l) };
            com_pintura(hwnd, |rt, st| {
                st.launch_hits.clear();
                match k {
                    Painel::Spotlight => pintar_spot(rt, st, hwnd),
                    Painel::Launchpad => pintar_launchpad(rt, st, hwnd),
                    Painel::Missao => crate::missao::pintar(rt, st, hwnd),
                    Painel::Central => crate::central::pintar(rt, st, hwnd),
                    Painel::Notificacoes => pintar_notificacoes(rt, st, hwnd),
                    Painel::Copiados => pintar_copiados(rt, st, hwnd),
                    Painel::Troca => pintar_troca(rt, st, hwnd),
                }
            });
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN => {
            let Some(k) = kind_do(hwnd) else { return LRESULT(0) };
            let esp = com(|st| st.escala);
            let (dx, dy) = crate::mouse_pos(hwnd, l, esp);
            let (x, y) = (dx * esp, dy * esp);
            clique_painel(k, hwnd, x, y);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN => {
            let Some(k) = kind_do(hwnd) else { return DefWindowProcW(hwnd, msg, w, l) };
            tecla_painel(k, w.0 as u32);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CHAR => {
            let Some(k) = kind_do(hwnd) else { return DefWindowProcW(hwnd, msg, w, l) };
            if let Some(ch) = char::from_u32(w.0 as u32) {
                if ch >= ' ' && ch != '\u{7f}' {
                    match k {
                        Painel::Spotlight => com(|st| {
                            st.spot.texto.push(ch);
                            st.spot.sel = 0;
                        }),
                        Painel::Launchpad => com(|st| st.launch_busca.push(ch)),
                        _ => {}
                    }
                    invalidar(hwnd);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn clique_painel(k: Painel, hwnd: HWND, x: f32, y: f32) {
    match k {
        Painel::Spotlight => {
            let esc = com(|st| st.escala);
            let conteudo = crate::rect_painel_conteudo(hwnd, esc);
            let campo_h = 40.0 * esc;
            let y0 = conteudo.y + 14.0 * esc + campo_h + 10.0 * esc;
            let idx = ((y - y0) / (52.0 * esc)) as i32;
            let itens = com(|st| {
                let c = st.spot.texto.clone();
                buscar_spot(st, &c)
            });
            if idx >= 0 && (idx as usize) < itens.len() {
                com(|st| st.spot.sel = idx as usize);
                let item = itens[idx as usize].clone();
                fechar_paineis(None);
                executar_spot(&item);
            }
        }
        Painel::Launchpad => {
            let hit = com(|st| st.launch_hits.iter().find(|(r, _)| r.contem(x, y)).map(|(_, p)| p.clone()));
            if let Some(p) = hit {
                fechar_paineis(None);
                let _ = apps_lista::lancar_caminho(&p);
            }
        }
        Painel::Missao => crate::missao::clique(x, y),
        Painel::Central => crate::central::clique(x, y),
        Painel::Notificacoes => {
            let limpar = com(|st| st.notif_limpar);
            let tempo = com(|st| st.notif_widget_tempo);
            if let Some(r) = limpar {
                if r.contem(x, y) {
                    com(|st| st.notificacoes.clear());
                    invalidar(hwnd);
                    return;
                }
            }
            if let Some(r) = tempo {
                if r.contem(x, y) {
                    fechar_paineis(None);
                    let _ = apps_lista::lancar_caminho(&dir_bin().join(larpmac_comum::nomes::WEATHER_EXE));
                }
            }
        }
        Painel::Copiados => {
            let idx = com(|st| st.copiados_hits.iter().find(|(r, _)| r.contem(x, y)).map(|(_, i)| *i));
            if let Some(i) = idx {
                let texto = com(|st| st.copiados.get(i).cloned());
                if let Some(t) = texto {
                    crate::escrever_texto_clipboard(&t);
                }
            }
        }
        Painel::Troca => {}
    }
}

fn tecla_painel(k: Painel, vk: u32) {
    const VK_ESC: u32 = 0x1B;
    const VK_RET: u32 = 0x0D;
    const VK_BK: u32 = 0x08;
    const VK_UP: u32 = 0x26;
    const VK_DN: u32 = 0x28;
    match k {
        Painel::Spotlight => match vk {
            VK_ESC => fechar_paineis(None),
            VK_BK => com(|st| {
                st.spot.texto.pop();
                st.spot.sel = 0;
            }),
            VK_DN => com(|st| st.spot.sel += 1),
            VK_UP => com(|st| st.spot.sel = st.spot.sel.saturating_sub(1)),
            VK_RET => {
                let item = com(|st| {
                    let c = st.spot.texto.clone();
                    let its = buscar_spot(st, &c);
                    its.get(st.spot.sel).cloned()
                });
                if let Some(it) = item {
                    fechar_paineis(None);
                    executar_spot(&it);
                    return;
                }
            }
            _ => {}
        },
        Painel::Launchpad => match vk {
            VK_ESC => {
                let tinha = com(|st| {
                    let t = st.launch_busca.is_empty();
                    st.launch_busca.clear();
                    !t
                });
                if tinha {
                    if let Some(h) = com(|st| st.paineis.get(&Painel::Launchpad).copied()) {
                        invalidar(h);
                    }
                    return;
                }
                fechar_paineis(None)
            }
            VK_BK => com(|st| {
                st.launch_busca.pop();
            }),
            VK_RET => {
                let alvo = com(|st| {
                    let q = st.launch_busca.to_lowercase();
                    st.apps_cache.iter().find(|a| a.nome.to_lowercase().contains(&q)).map(|a| a.caminho.clone())
                });
                if let Some(p) = alvo {
                    fechar_paineis(None);
                    let _ = apps_lista::lancar_caminho(&p);
                    return;
                }
            }
            _ => {}
        },
        Painel::Missao => {
            if vk == VK_ESC {
                fechar_paineis(None)
            }
        }
        Painel::Central => {
            if vk == VK_ESC {
                fechar_paineis(None)
            }
        }
        Painel::Notificacoes | Painel::Copiados => {
            if vk == VK_ESC {
                fechar_paineis(None)
            }
        }
        Painel::Troca => {}
    }
    if vk != 0x09 {
        // generic invalidate for spotlight/launchpad typing feedback
        if matches!(k, Painel::Spotlight | Painel::Launchpad) {
            if let Some(h) = com(|st| st.paineis.get(&k).copied()) {
                invalidar(h);
            }
        }
    }
}

pub fn _unused(_r: RECT, _h: HWND) {
    let _ = unsafe { ShowWindow(HWND::default(), SW_HIDE) };
}
