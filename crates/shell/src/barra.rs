//! Menu bar: apple menu, foreground-app menu, Window and Help menus on the
//! left; connectivity icons and the clock (Notification Center) on the right.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, GetWindowTextW, PostMessageW,
    ShowWindow, WM_LBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN,
    WINDOW_EX_STYLE, WINDOW_STYLE, WS_EX_TOPMOST, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::{self, Alinhar};

use crate::apps_lista;
use crate::{com, com_pintura, dir_bin, esconder, invalidar, mesa, mostrar_painel, pedir_saida, Estado, Painel};

pub const BARRA_CLASS: &str = "LarpMacBarra";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarraAcao {
    Apple,
    App,
    Janela,
    Ajuda,
    Wifi,
    Vol,
    Spot,
    Central,
    Relogio,
}

#[derive(Clone, Debug)]
pub struct BarraHit {
    pub rect: Retangulo, // physical px
    pub acao: BarraAcao,
}

pub fn altura_barra(esp: f32) -> f32 {
    30.0 * esp
}

pub fn criar_barra() {
    let esp = com(|st| st.escala);
    crate::criar_classe(BARRA_CLASS, Some(proc_barra));
    let (sw, _sh) = monitor_primario();
    let h = altura_barra(esp) as i32;
    let classe: Vec<u16> = BARRA_CLASS.encode_utf16().chain([0]).collect();
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0),
            windows::core::PCWSTR(classe.as_ptr()),
            windows::core::PCWSTR("LarpMacBarra\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            WINDOW_STYLE(WS_POPUP.0 | WS_VISIBLE.0),
            0,
            0,
            sw,
            h,
            None,
            None,
            unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default() },
            None,
        )
    };
    let hwnd = match hwnd {
        Ok(hh) => hh,
        Err(_) => HWND::default(),
    };
    com(|st| st.hwnd_barra = hwnd);
    larpmac_comum::win::dwm::aplicar_backdrop(hwnd, larpmac_comum::win::dwm::Backdrop::MicaAlt, com(|st| st.ajustes.escuro), false);
    let _ = esp;
}

pub fn monitor_primario() -> (i32, i32) {
    let w = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) };
    let h = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN) };
    (w, h)
}

fn medir(rt: &ID2D1RenderTarget, texto: &str, tamanho: f32, negrito: bool) -> f32 {
    let _ = rt;
    if let Some(fmt) = larpmac_comum::win::texto::formato(tamanho, negrito) {
        if let Ok((w, _)) = larpmac_comum::win::texto::medir(&fmt, texto, 2000.0) {
            return w;
        }
    }
    texto.chars().count() as f32 * tamanho * 0.55
}

fn desenhar_apple(rt: &ID2D1RenderTarget, cx: f32, cy: f32, esc: f32, vermelho: bool) {
    let c = if vermelho { (0.92, 0.25, 0.18, 1.0) } else { (1.0, 1.0, 1.0, 1.0) };
    unsafe {
        // body: two overlapping circles + top dip illusion
        desenho::desenhar_circulo(rt, cx - 4.0 * esc, cy + 2.0 * esc, 6.5 * esc, c);
        desenho::desenhar_circulo(rt, cx + 4.0 * esc, cy + 2.0 * esc, 6.5 * esc, c);
        desenho::desenhar_circulo(rt, cx, cy + 5.0 * esc, 6.0 * esc, c);
        // leaf
        let verde = (0.25, 0.70, 0.30, 1.0);
        desenho::desenhar_circulo(rt, cx + 3.5 * esc, cy - 7.0 * esc, 3.2 * esc, verde);
        // stem
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor((0.45, 0.30, 0.15, 1.0))) {
            let _ = rt.DrawLine(D2D_POINT_2F { x: cx, y: cy - 2.0 * esc }, D2D_POINT_2F { x: cx + 1.5 * esc, y: cy - 7.0 * esc }, &br, 1.6 * esc, None);
        }
    }
}

fn desenhar(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let (w, h) = crate::rect_cliente(hwnd);
    let (w, h) = (w as f32, h as f32);
    let esc = st.escala;
    let pal = st.paleta();
    let contorno = st.ajustes.vidro_contorno;
    desenho::desenhar_vidro(rt, Retangulo::novo(0.0, 0.0, w, h), 0.0, &pal, contorno, None, Some(&st.luz), st.ajustes.escuro);
    // hairline at the bottom
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor_a((0.0, 0.0, 0.0, 1.0), if st.ajustes.escuro { 0.25 } else { 0.12 })) {
            let _ = rt.DrawLine(D2D_POINT_2F { x: 0.0, y: h - 0.5 }, D2D_POINT_2F { x: w, y: h - 0.5 }, &br, 1.0, None);
        }
    }
    let tamanho = 13.0 * esc;
    let mut hits: Vec<BarraHit> = Vec::new();
    let mut x = 8.0 * esc;
    // apple
    desenhar_apple(rt, x + 14.0 * esc, h / 2.0, esc, st.ajustes.tema.liquido());
    hits.push(BarraHit { rect: Retangulo::novo(x, 1.0, 28.0 * esc, h - 2.0), acao: BarraAcao::Apple });
    x += 30.0 * esc;
    // app name
    let app = st.barra_app_nome.clone();
    let aw = medir(rt, &app, tamanho, true);
    desenho::desenhar_texto_linha(rt, &app, x + 9.0 * esc, h / 2.0, aw + 4.0, tamanho, true, pal.texto, Alinhar::Esquerda);
    hits.push(BarraHit { rect: Retangulo::novo(x, 1.0, aw + 18.0 * esc, h - 2.0), acao: BarraAcao::App });
    x += aw + 20.0 * esc;
    for (rotulo, acao) in [("Janela", BarraAcao::Janela), ("Ajuda", BarraAcao::Ajuda)] {
        let tw = medir(rt, rotulo, tamanho, false);
        desenho::desenhar_texto_linha(rt, rotulo, x + 9.0 * esc, h / 2.0, tw + 4.0, tamanho, false, pal.texto, Alinhar::Esquerda);
        hits.push(BarraHit { rect: Retangulo::novo(x, 1.0, tw + 18.0 * esc, h - 2.0), acao });
        x += tw + 20.0 * esc;
    }
    // right side
    let mut rx = w - 10.0 * esc;
    let relogio = crate::relogio_barra(st.ajustes.mostrar_relogio_segundos);
    let rw = medir(rt, &relogio, tamanho, false);
    rx -= rw + 18.0 * esc;
    hits.push(BarraHit { rect: Retangulo::novo(rx, 1.0, rw + 18.0 * esc, h - 2.0), acao: BarraAcao::Relogio });
    desenho::desenhar_texto_linha(rt, &relogio, rx + 9.0 * esc, h / 2.0, rw + 4.0, tamanho, false, pal.texto, Alinhar::Esquerda);
    st.minuto_barra = relogio;
    rx -= 34.0 * esc;
    hits.push(BarraHit { rect: Retangulo::novo(rx, 1.0, 34.0 * esc, h - 2.0), acao: BarraAcao::Central });
    desenhar_icone_central(rt, rx + 17.0 * esc, h / 2.0, esc, pal.texto);
    rx -= 30.0 * esc;
    hits.push(BarraHit { rect: Retangulo::novo(rx, 1.0, 30.0 * esc, h - 2.0), acao: BarraAcao::Spot });
    desenhar_icone_lupa(rt, rx + 15.0 * esc, h / 2.0, esc, pal.texto);
    // volume + wifi + battery
    let vol_txt = if st.cc.volume == 0 { "🔇" } else if st.cc.volume < 50 { "🔉" } else { "🔊" };
    rx -= 30.0 * esc;
    hits.push(BarraHit { rect: Retangulo::novo(rx, 1.0, 30.0 * esc, h - 2.0), acao: BarraAcao::Vol });
    desenho::desenhar_texto_linha(rt, vol_txt, rx, h / 2.0, 30.0 * esc, 14.0 * esc, false, pal.texto, Alinhar::Centro);
    let wifi_txt = if st.cc.avion { "✈" } else if st.cc.wifi { "📶" } else { "🚫" };
    rx -= 30.0 * esc;
    hits.push(BarraHit { rect: Retangulo::novo(rx, 1.0, 30.0 * esc, h - 2.0), acao: BarraAcao::Wifi });
    desenho::desenhar_texto_linha(rt, wifi_txt, rx, h / 2.0, 30.0 * esc, 14.0 * esc, false, pal.texto, Alinhar::Centro);
    // battery
    let pct = crate::porcentagem_bateria();
    let bx = rx - 34.0 * esc;
    desenhar_bateria(rt, bx + 4.0 * esc, h / 2.0, esc, pct, pal.texto);
    st.barra_hits = hits;
}

fn desenhar_icone_lupa(rt: &ID2D1RenderTarget, cx: f32, cy: f32, esc: f32, c: (f32, f32, f32, f32)) {
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor(c)) {
            let _ = rt.DrawEllipse(&windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx - 2.0 * esc, y: cy - 2.0 * esc }, radiusX: 5.5 * esc, radiusY: 5.5 * esc }, &br, 1.8 * esc, None);
            let _ = rt.DrawLine(D2D_POINT_2F { x: cx + 2.0 * esc, y: cy + 2.0 * esc }, D2D_POINT_2F { x: cx + 7.0 * esc, y: cy + 7.0 * esc }, &br, 1.8 * esc, None);
        }
    }
}
fn desenhar_icone_central(rt: &ID2D1RenderTarget, cx: f32, cy: f32, esc: f32, c: (f32, f32, f32, f32)) {
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor(c)) {
            for i in 0..3 {
                let y = cy + (i as f32 - 1.0) * 6.0 * esc;
                let _ = rt.DrawLine(D2D_POINT_2F { x: cx - 8.0 * esc, y }, D2D_POINT_2F { x: cx + 8.0 * esc, y }, &br, 1.6 * esc, None);
                desenho::desenhar_circulo(rt, cx + if i == 1 { -4.0 } else { 3.0 } * esc, y, 2.4 * esc, c);
            }
        }
    }
}
fn desenhar_bateria(rt: &ID2D1RenderTarget, x: f32, cy: f32, esc: f32, pct: u8, c: (f32, f32, f32, f32)) {
    unsafe {
        if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor(c)) {
            let rect = desenho::rect_d2d(Retangulo::novo(x, cy - 5.0 * esc, 20.0 * esc, 10.0 * esc));
            let _ = rt.DrawRoundedRectangle(&windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT { rect, radiusX: 2.5 * esc, radiusY: 2.5 * esc }, &br, 1.2 * esc, None);
            let _ = rt.FillRectangle(&desenho::rect_d2d(Retangulo::novo(x + 21.0 * esc, cy - 2.5 * esc, 2.0 * esc, 5.0 * esc)), &br);
            let cheia = (pct as f32 / 100.0 * 16.0 * esc).max(0.0);
            if cheia > 0.5 {
                let _ = rt.FillRectangle(&desenho::rect_d2d(Retangulo::novo(x + 2.0 * esc, cy - 3.0 * esc, cheia, 6.0 * esc)), &br);
            }
        }
    }
}

unsafe extern "system" fn proc_barra(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            com_pintura(hwnd, |rt, st| desenhar(rt, st, hwnd));
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let esp = com(|st| st.escala);
            let (dx, dy) = crate::mouse_pos(hwnd, l, esp);
            let (x, y) = (dx * esp, dy * esp);
            let hit = com(|st| st.barra_hits.iter().find(|h| h.rect.contem(x, y)).map(|h| h.acao));
            if let Some(a) = hit {
                acao(hwnd, a);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            crate::alternar_painel(Painel::Notificacoes);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn ponto_menu() -> (i32, i32) {
    // menus drop from the bar (y = bar height); x varies — callers pass their own via hit rect
    let esc = com(|st| st.escala);
    (0, altura_barra(esc) as i32)
}

fn acao(hwnd: HWND, a: BarraAcao) {
    match a {
        BarraAcao::Apple => {
            let (x, y) = (6, ponto_menu().1);
            menu_apple(hwnd, x, y);
        }
        BarraAcao::App => {
            let esc = com(|st| st.escala);
            let app = com(|st| st.barra_app_nome.clone());
            let x_rect = com(|st| st.barra_hits.iter().find(|h| h.acao == BarraAcao::App).map(|h| h.rect.x).unwrap_or(36.0 * esc));
            menu_app(hwnd, x_rect as i32, altura_barra(esc) as i32, &app);
        }
        BarraAcao::Janela => {
            let esc = com(|st| st.escala);
            let x_rect = com(|st| st.barra_hits.iter().find(|h| h.acao == BarraAcao::Janela).map(|h| h.rect.x).unwrap_or(120.0 * esc));
            menu_janela(hwnd, x_rect as i32, altura_barra(esc) as i32);
        }
        BarraAcao::Ajuda => {
            let esc = com(|st| st.escala);
            let x_rect = com(|st| st.barra_hits.iter().find(|h| h.acao == BarraAcao::Ajuda).map(|h| h.rect.x).unwrap_or(180.0 * esc));
            menu_ajuda(hwnd, x_rect as i32, altura_barra(esc) as i32);
        }
        BarraAcao::Wifi | BarraAcao::Vol | BarraAcao::Central => crate::alternar_painel(Painel::Central),
        BarraAcao::Spot => crate::alternar_painel(Painel::Spotlight),
        BarraAcao::Relogio => crate::alternar_painel(Painel::Notificacoes),
    }
}

fn menu_apple(hwnd: HWND, x: i32, y: i32) {
    let itens: [(u32, &str); 13] = [
        (1, "Sobre Este Mac"),
        (2, "Ajustes do Sistema…"),
        (0, ""),
        (3, "Finder"),
        (4, "Spotlight"),
        (5, "Launchpad"),
        (6, "Mission Control"),
        (0, ""),
        (7, "Forçar Saída…"),
        (0, ""),
        (8, "Reiniciar o Shell do LarpMac"),
        (9, "Voltar para o Windows"),
        (10, "Desligar…"),
    ];
    match mesa::menu_popup(hwnd, x, y, &itens) {
        Some(1) | Some(2) => {
            let exe = dir_bin().join(larpmac_comum::nomes::SETTINGS_EXE);
            let _ = apps_lista::lancar_caminho(&exe);
        }
        Some(3) => {
            let exe = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
            let _ = apps_lista::lancar_caminho(&exe);
        }
        Some(4) => mostrar_painel(Painel::Spotlight),
        Some(5) => mostrar_painel(Painel::Launchpad),
        Some(6) => mostrar_painel(Painel::Missao),
        Some(7) => {
            let exe = dir_bin().join("LarpMacForceQuit.exe");
            let _ = apps_lista::lancar_caminho(&exe);
        }
        Some(8) => {
            // spawn a fresh shell that waits for this pid, then exit
            let pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
            let exe = dir_bin().join(larpmac_comum::nomes::SHELL_EXE);
            mesa::lancar_com_args(&exe, &format!("--esperar-pid {pid}"));
            pedir_saida(false);
        }
        Some(9) => pedir_saida(true),
        Some(10) => {
            let _ = std::process::Command::new("shutdown.exe").args(["/s", "/t", "5"]).spawn();
        }
        _ => {}
    }
}

fn menu_app(hwnd: HWND, x: i32, y: i32, app: &str) {
    let rotulo_sair = format!("Sair de {app}");
    let itens: [(u32, &str); 5] = [(1, "Sobre o aplicativo"), (0, ""), (2, "Ajustes do Sistema…"), (0, ""), (3, &rotulo_sair)];
    match mesa::menu_popup(hwnd, x, y, &itens) {
        Some(1) => {
            let exe = dir_bin().join(larpmac_comum::nomes::SETTINGS_EXE);
            mesa::lancar_com_args(&exe, "--sobre");
        }
        Some(2) => {
            let exe = dir_bin().join(larpmac_comum::nomes::SETTINGS_EXE);
            let _ = apps_lista::lancar_caminho(&exe);
        }
        Some(3) => {
            let fg = unsafe { GetForegroundWindow() };
            if !fg.0.is_null() {
                unsafe {
                    let _ = PostMessageW(fg, windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        _ => {}
    }
}

fn menu_janela(hwnd: HWND, x: i32, y: i32) {
    let itens: [(u32, &str); 6] = [(1, "Minimizar"), (2, "Zoom"), (3, "Fechar janela"), (0, ""), (4, "Mission Control"), (5, "Trazer tudo para a frente")];
    let fg = unsafe { GetForegroundWindow() };
    match mesa::menu_popup(hwnd, x, y, &itens) {
        Some(1) => unsafe {
            let _ = ShowWindow(fg, windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
        },
        Some(2) => unsafe {
            if fg.0.is_null() { } else if windows::Win32::UI::WindowsAndMessaging::IsZoomed(fg).as_bool() {
                let _ = ShowWindow(fg, windows::Win32::UI::WindowsAndMessaging::SW_RESTORE);
            } else {
                let _ = ShowWindow(fg, windows::Win32::UI::WindowsAndMessaging::SW_MAXIMIZE);
            }
        },
        Some(3) => unsafe {
            if !fg.0.is_null() {
                let _ = PostMessageW(fg, windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        },
        Some(4) => mostrar_painel(Painel::Missao),
        Some(5) => {
            for j in apps_lista::janelas_topo() {
                apps_lista::focar_janela(j.hwnd);
            }
        }
        _ => {}
    }
}

fn menu_ajuda(hwnd: HWND, x: i32, y: i32) {
    let itens: [(u32, &str); 4] = [(1, "Atalhos de teclado"), (2, "Ajuda do Finder"), (0, ""), (3, "Sobre o LarpMac")];
    match mesa::menu_popup(hwnd, x, y, &itens) {
        Some(1) => abrir_ajuda(),
        Some(2) => {
            let exe = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
            mesa::lancar_com_args(&exe, &crate::dir_dados_criar().join("ajuda.txt").to_string_lossy());
      let exe = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
            mesa::lancar_com_args(&exe, &crate::dir_dados_criar().join("ajuda.txt").to_string_lossy());
        }
        Some(3) => {
            let exe = dir_bin().join(larpmac_comum::nomes::SETTINGS_EXE);
            mesa::lancar_com_args(&exe, "--sobre");
        }
        _ => {}
    }
}

fn abrir_ajuda() {
    let arq = crate::dir_dados_criar().join("ajuda.txt");
    if !arq.exists() {
        let _ = std::fs::write(&arq, "Atalhos do LarpMac\n==================\n\nCtrl+Espaço        Spotlight\nTecla Windows      Launchpad\nCtrl+↑ ou F3        Mission Control\nAlt+Tab            Alternador de aplicativos do LarpMac\nWin+V              Histórico da área de transferência\nWin+Shift+S        Captura de tela\nCtrl+Alt+Shift+F11 Sair para o Windows (emergência)\nCtrl+Alt+Shift+F12 Sair do shell\nEsc                Fechar painéis\n\nO applet está no menu da maçã.\n");
    }
    let exe = dir_bin().join("LarpMacTextEdit.exe");
    mesa::lancar_com_args(&exe, &arq.to_string_lossy());
}

pub fn atualizar_app_foreground() {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return;
    }
    let classe = larpmac_comum::win::dwm::titulo_classe(fg);
    if classe.starts_with("LarpMac") {
        return; // our own surfaces don't rename the app menu
    }
    let mut pid = 0u32;
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(fg, Some(&mut pid));
    }
    let exe = apps_lista::exe_de_pid(pid);
    let stem = Path::new(&exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let nome = if stem.is_empty() {
        let mut buf = vec![0u16; 256];
        let n = unsafe { GetWindowTextW(fg, &mut buf) };
        buf.truncate(n.max(0) as usize);
        String::from_utf16_lossy(&buf)
    } else {
        apps_lista::nome_amigavel(&stem)
    };
    let mudou = com(|st| {
        if st.barra_app_nome != nome || st.barra_app_exe != exe {
            st.barra_app_nome = nome;
            st.barra_app_exe = exe;
            true
        } else {
            false
        }
    });
    if mudou {
        let h = com(|st| st.hwnd_barra);
        invalidar(h);
    }
}

pub fn atualizar_relogio_se_mudou() {
    let seg = com(|st| st.ajustes.mostrar_relogio_segundos);
    let agora = crate::relogio_barra(seg);
    let mudou = com(|st| {
        if st.minuto_barra != agora {
            st.minuto_barra = agora.clone();
            true
        } else {
            false
        }
    });
    if mudou {
        let h = com(|st| st.hwnd_barra);
        invalidar(h);
    }
    let _ = esconder::barra_tarefas_visivel();
    let _ = POINT::default();
    let _ = RECT::default();
}
