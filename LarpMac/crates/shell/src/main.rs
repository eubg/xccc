#![windows_subsystem = "windows"]
//! LarpMacShell — the desktop shell process.
//!
//! Owns: the desktop (layered icon windows over the real Explorer wallpaper,
//! Explorer's own icons/taskbar hidden), the top menu bar, the Dock, and all
//! panels (Spotlight, Launchpad, Mission Control, Control Center,
//! Notification Center, clipboard history, Alt+Tab switcher). Installs the
//! keyboard/foreground hooks and the title-bar hook. Emergency exit:
//! Ctrl+Alt+Shift+F11 brings Explorer back immediately, F12 quits the shell.

pub mod apps_lista;
pub mod barra;
pub mod central;
pub mod dock;
pub mod esconder;
pub mod mesa;
pub mod missao;
pub mod paineis;
pub mod teclas;
pub mod titulo;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};

#[link(name = "kernel32")]
extern "system" {
    #[link_name = "CreateMutexW"]
    fn CreateMutexW_FFI(lp_attributes: *const core::ffi::c_void, initial_owner: i32, lpname: PCWSTR) -> HANDLE;
    #[link_name = "SetDeviceGammaRamp"]
    fn SetDeviceGammaRamp_FFI(hdc: *mut core::ffi::c_void, ramp: *const core::ffi::c_void) -> i32;
}
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1RenderTarget};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetWindowRect,
    PostMessageW, RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage, HHOOK, MSG, SW_HIDE, SW_SHOW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_SETTINGCHANGE, WM_SHOWWINDOW,
    PostQuitMessage, WM_TIMER, WS_CLIPSIBLINGS, WS_VISIBLE,
};

use larpmac_comum::ajustes::Ajustes;
use larpmac_comum::nomes;
use larpmac_comum::tema::{Paleta, Tema};
use larpmac_comum::vidro::{MolaLuz, Retangulo};

use apps_lista::AppLista;

pub const WM_LARPMAC_FG: u32 = windows::Win32::UI::WindowsAndMessaging::WM_USER + 20;
pub const WM_LARPMAC_RELOAD: u32 = windows::Win32::UI::WindowsAndMessaging::WM_USER + 21;
pub const WM_CLIPBOARDUPDATE: u32 = 0x031D;
pub const HOTKEY_SAIR_EMERGENCIA: i32 = 9001;
pub const HOTKEY_SAIR: i32 = 9002;
pub const HOTKEY_SPOTLIGHT: i32 = 9003;

#[derive(Clone, Debug)]
pub struct Notif {
    pub app: String,
    pub titulo: String,
    pub corpo: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Painel {
    Spotlight,
    Launchpad,
    Missao,
    Central,
    Notificacoes,
    Copiados,
    Troca,
}

pub struct Estado {
    pub ajustes: Ajustes,
    pub escala: f32,
    pub hwnd_oculta: HWND,
    pub hwnd_barra: HWND,
    pub hwnd_dock: HWND,
    pub paineis: BTreeMap<Painel, HWND>,
    pub fundos_painel: HashMap<Painel, ID2D1Bitmap>,
    pub rts: HashMap<isize, ID2D1HwndRenderTarget>,
    pub luz: MolaLuz,
    // domain state (owned by their modules)
    pub mesa_icones: Vec<mesa::IconeMesa>,
    pub mesa_selecionado: Option<usize>,
    pub mesa_arrastando: Option<(usize, i32, i32)>,
    pub barra_hits: Vec<barra::BarraHit>,
    pub barra_app_nome: String,
    pub barra_app_exe: String,
    pub dock_itens: Vec<dock::DockItem>,
    pub dock_escalas: Vec<f32>,
    pub dock_fonte: Vec<ID2D1Bitmap>,
    pub dock_mouse: Option<(f32, f32)>,
    pub dock_hover: Option<usize>,
    pub dock_bounce_ate: HashMap<usize, u64>,
    pub dock_assinatura: String,
    pub spot: paineis::SpotState,
    pub launch_busca: String,
    pub apps_cache: Vec<AppLista>,
    pub cc: central::CcState,
    pub notificacoes: Vec<Notif>,
    pub copiados: Vec<String>,
    pub missao: missao::MissaoState,
    pub troca: paineis::TrocaState,
    pub launch_hits: Vec<(Retangulo, PathBuf)>,
    pub copiados_hits: Vec<(Retangulo, usize)>,
    pub notif_limpar: Option<Retangulo>,
    pub notif_widget_tempo: Option<Retangulo>,
    // fuga / hooks
    pub hook_teclado: Option<HHOOK>,
    pub hook_fg: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    pub titulo_lig: Option<titulo::LigacaoTitulo>,
    pub ajustes_mtime: Option<SystemTime>,
    pub minuto_barra: String,
    pub saida_devolver: bool,
}

thread_local! {
    pub static ESTADO: RefCell<Estado> = RefCell::new(Estado::inicial());
}

impl Estado {
    fn inicial() -> Estado {
        Estado {
            ajustes: Ajustes::carregar(),
            escala: 1.0,
            hwnd_oculta: HWND::default(),
            hwnd_barra: HWND::default(),
            hwnd_dock: HWND::default(),
            paineis: BTreeMap::new(),
            fundos_painel: HashMap::new(),
            rts: HashMap::new(),
            luz: MolaLuz::nova(),
            mesa_icones: Vec::new(),
            mesa_selecionado: None,
            mesa_arrastando: None,
            barra_hits: Vec::new(),
            barra_app_nome: "Finder".into(),
            barra_app_exe: String::new(),
            dock_itens: Vec::new(),
            dock_escalas: Vec::new(),
            dock_fonte: Vec::new(),
            dock_mouse: None,
            dock_hover: None,
            dock_bounce_ate: HashMap::new(),
            dock_assinatura: String::new(),
            spot: paineis::SpotState::default(),
            launch_busca: String::new(),
            apps_cache: Vec::new(),
            cc: central::CcState::default(),
            notificacoes: Vec::new(),
            copiados: Vec::new(),
            missao: missao::MissaoState::default(),
            troca: paineis::TrocaState::default(),
            launch_hits: Vec::new(),
            copiados_hits: Vec::new(),
            notif_limpar: None,
            notif_widget_tempo: None,
            hook_teclado: None,
            hook_fg: windows::Win32::UI::Accessibility::HWINEVENTHOOK::default(),
            titulo_lig: None,
            ajustes_mtime: None,
            minuto_barra: String::new(),
            saida_devolver: false,
        }
    }
    pub fn paleta(&self) -> Paleta {
        self.ajustes.tema.paleta(self.ajustes.escuro)
    }
    pub fn tema(&self) -> Tema {
        self.ajustes.tema
    }
}

pub fn com<T>(f: impl FnOnce(&mut Estado) -> T) -> T {
    ESTADO.with(|e| f(&mut e.borrow_mut()))
}
pub fn hwnd_chave(h: HWND) -> isize {
    h.0 as isize
}

pub fn dir_bin() -> PathBuf {
    apps_lista::dir_do_exe()
}
pub fn dir_dados() -> PathBuf {
    #[cfg(windows)]
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(v).join(nomes::DATA_SUBDIR);
    }
    PathBuf::from(".larpmac")
}

/// Scale factor (physical/DIP) from the system DPI.
pub fn escala_sistema() -> f32 {
    (unsafe { GetDpiForSystem() }.max(96) as f32) / 96.0
}

pub fn criar_classe(nome: &str, proc: windows::Win32::UI::WindowsAndMessaging::WNDPROC) {
    let wide: Vec<u16> = nome.encode_utf16().chain([0]).collect();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: Default::default(),
        lpfnWndProc: proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default().into() },
        hIcon: Default::default(),
        hCursor: unsafe { windows::Win32::UI::WindowsAndMessaging::LoadCursorW(None, windows::Win32::UI::WindowsAndMessaging::IDC_ARROW).unwrap_or_default() },
        hbrBackground: Default::default(),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: PCWSTR(wide.as_ptr()),
        hIconSm: Default::default(),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }
    // leak the wide string: class name must outlive the class registration use
    std::mem::forget(wide);
}

pub fn criar_janela(classe: &str, titulo: &str, x: i32, y: i32, w: i32, h: i32, estilo: WINDOW_STYLE, ex: WINDOW_EX_STYLE, visivel: bool) -> HWND {
    let c: Vec<u16> = classe.encode_utf16().chain([0]).collect();
    let t: Vec<u16> = titulo.encode_utf16().chain([0]).collect();
    let est = if visivel { estilo.0 | WS_VISIBLE.0 } else { estilo.0 };
    let hwnd = unsafe {
        CreateWindowExW(ex, PCWSTR(c.as_ptr()), PCWSTR(t.as_ptr()), WINDOW_STYLE(est | WS_CLIPSIBLINGS.0), x, y, w, h, None, None, unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default() }, None)
    };
    match hwnd {
        Ok(h) => h,
        Err(_) => HWND::default(),
    }
}

pub fn rect_cliente(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r);
    }
    ((r.right - r.left).max(1), (r.bottom - r.top).max(1))
}

/// Get (creating/resizing if needed) the D2D render target for a window.
pub fn obter_rt(st: &mut Estado, hwnd: HWND) -> Option<ID2D1HwndRenderTarget> {
    let (w, h) = rect_cliente(hwnd);
    let k = hwnd_chave(hwnd);
    if let Some(rt) = st.rts.get(&k) {
        let cur = unsafe { rt.GetSize() };
        if cur.width as i32 == w && cur.height as i32 == h {
            return Some(rt.clone());
        }
        let sz = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: w as u32, height: h as u32 };
        unsafe {
            let _ = rt.Resize(&sz);
        }
        return Some(rt.clone());
    }
    let rt = larpmac_comum::win::desenho::criar_rt(hwnd, w as u32, h as u32)?;
    st.rts.insert(k, rt.clone());
    Some(rt)
}

/// Run a paint: BeginDraw + transparent clear + [f] + EndDraw.
pub fn com_pintura(hwnd: HWND, f: impl FnOnce(&ID2D1HwndRenderTarget, &mut Estado)) {
    let rt = match com(|st| obter_rt(st, hwnd)) {
        Some(r) => r,
        None => return,
    };
    unsafe {
        rt.BeginDraw();
        let _ = rt.Clear(Some(&larpmac_comum::win::desenho::cor((0.0, 0.0, 0.0, 0.0))));
        ESTADO.with(|e| {
            let mut st = e.borrow_mut();
            f(&rt, &mut st);
        });
        let r = rt.EndDraw(None, None);
        if r.is_err() {
            com(|st| {
                st.rts.remove(&hwnd_chave(hwnd));
            });
        }
    }
}

pub fn invalidar(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, windows::Win32::Foundation::BOOL::from(false));
    }
}

pub fn invalidar_tudo() {
    let (barra, dock, oculta, paineis): (HWND, HWND, HWND, Vec<HWND>) = com(|st| {
        (st.hwnd_barra, st.hwnd_dock, st.hwnd_oculta, st.paineis.values().copied().collect())
    });
    invalidar(barra);
    invalidar(dock);
    for p in paineis {
        invalidar(p);
    }
    let _ = oculta;
    mesa::repintar_todos();
}

pub fn guardar_ajustes(st: &mut Estado) {
    let _ = st.ajustes.salvar();
    st.ajustes_mtime = std::fs::metadata(Ajustes::caminho_padrao()).and_then(|m| m.modified()).ok();
    larpmac_comum::win::registro::avisar_windows();
}

pub fn recarregar_ajustes() {
    com(|st| {
        st.ajustes = Ajustes::carregar();
        st.ajustes_mtime = std::fs::metadata(Ajustes::caminho_padrao()).and_then(|m| m.modified()).ok();
        for rt in st.rts.values() {
            let _ = rt;
        }
        st.rts.clear();
    });
    invalidar_tudo();
}

pub fn notificar(app: &str, titulo: &str, corpo: &str) {
    com(|st| {
        st.notificacoes.insert(0, Notif { app: app.into(), titulo: titulo.into(), corpo: corpo.into() });
        st.notificacoes.truncate(50);
    });
    if painel_visivel(Painel::Notificacoes) {
        if let Some(h) = com(|st| st.paineis.get(&Painel::Notificacoes).copied()) {
            invalidar(h);
        }
    }
}

pub fn painel_visivel(k: Painel) -> bool {
    let h = com(|st| st.paineis.get(&k).copied());
    match h {
        Some(hh) => unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hh).as_bool() },
        None => false,
    }
}

pub fn fechar_paineis(exceto: Option<Painel>) {
    let hwnds: Vec<HWND> = com(|st| {
        st.paineis.iter().filter(|(k, _)| Some(**k) != exceto).map(|(_, h)| *h).collect()
    });
    for h in hwnds {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

/// Capture the real backdrop for a panel about to be shown (vidro real):
/// the panel is still hidden, so a screen BitBlt sees what is really
/// behind it. Falls back to plain DWM acrylic on any failure.
pub fn capturar_fundo_painel(st: &mut Estado, kind: Painel) {
    if !st.ajustes.vidro_real || !st.ajustes.tema.liquido() || st.ajustes.reduzir_transparencia {
        return;
    }
    if matches!(kind, Painel::Launchpad | Painel::Missao) {
        return; // fullscreen: capture is pointless/expensive
    }
    let Some(&hwnd) = st.paineis.get(&kind) else { return };
    let Some(rt) = st.rts.get(&hwnd_chave(hwnd)).cloned() else { return };
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
        return;
    }
    if let Some(bmp) = larpmac_comum::win::captura::capturar_fundo(&rt, r.left, r.top, r.right - r.left, r.bottom - r.top) {
        st.fundos_painel.insert(kind, bmp);
    }
}

pub fn mostrar_painel(kind: Painel) {
    let hwnd = paineis::obter_painel(kind);
    if hwnd.0.is_null() {
        return;
    }
    fechar_paineis(Some(kind));
    if kind == Painel::Missao {
        com(|st| missao::ao_abrir(st));
    }
    com(|st| capturar_fundo_painel(st, kind));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(hwnd);
        let _ = SetWindowPos(hwnd, windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST, 0, 0, 0, 0, windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE);
    }
    invalidar(hwnd);
}

pub fn alternar_painel(kind: Painel) {
    if painel_visivel(kind) {
        fechar_paineis(None);
    } else {
        mostrar_painel(kind);
    }
}

// ---------------------------------------------------------------------------
// Small system helpers used by several modules

pub fn dir_dados_criar() -> PathBuf {
    let d = dir_dados();
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn hora_agora() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let (h, ap) = hora12(st.wHour as i32);
    format!("{}:{:02} {}", h, st.wMinute, ap)
}
pub fn hora_agora_segundos() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let (h, ap) = hora12(st.wHour as i32);
    format!("{}:{:02}:{:02} {}", h, st.wMinute, st.wSecond, ap)
}
fn hora12(h: i32) -> (i32, &'static str) {
    let ap = if h >= 12 { "PM" } else { "AM" };
    let hh = match h % 12 {
        0 => 12,
        v => v,
    };
    (hh, ap)
}
pub fn relogio_barra(segundos: bool) -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let dias = ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"];
    let meses = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    let d = dias.get((st.wDayOfWeek as usize).min(6)).unwrap_or(&"");
    let m = meses.get(((st.wMonth.saturating_sub(1)) as usize).min(11)).unwrap_or(&"");
    if segundos {
        format!("{d} {dnom} {m}  {t}", dnom = st.wDay, t = hora_agora_segundos())
    } else {
        format!("{d} {dnom} {m}  {t}", dnom = st.wDay, t = hora_agora())
    }
}
pub fn data_extenso() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let dias = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let meses = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!(
        "{}, {} de {}",
        dias.get(st.wDayOfWeek as usize).unwrap_or(&""),
        st.wDay,
        meses.get((st.wMonth.saturating_sub(1)) as usize).unwrap_or(&"")
    )
}

pub fn porcentagem_bateria() -> u8 {
    let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe {
        if windows::Win32::System::Power::GetSystemPowerStatus(&mut s).is_ok() {
            if s.BatteryLifePercent == 255 {
                100
            } else {
                s.BatteryLifePercent
            }
        } else {
            100
        }
    }
}
pub fn na_rede_electrica() -> bool {
    let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut s).is_ok() && s.ACLineStatus != 0 }
}

pub fn definir_papel_parede(caminho: &std::path::Path) -> bool {
    let wide: Vec<u16> = caminho.to_string_lossy().encode_utf16().chain([0]).collect();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            windows::Win32::UI::WindowsAndMessaging::SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut core::ffi::c_void),
            windows::Win32::UI::WindowsAndMessaging::SPIF_UPDATEINIFILE | windows::Win32::UI::WindowsAndMessaging::SPIF_SENDWININICHANGE,
        )
        .is_ok()
    }
}

pub fn ler_texto_clipboard() -> Option<String> {
    unsafe {
        if windows::Win32::System::DataExchange::OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let h = windows::Win32::System::DataExchange::GetClipboardData(13 /* CF_UNICODETEXT */);
        let mut out = None;
        if let Ok(hh) = h {
            let p = windows::Win32::System::Memory::GlobalLock(windows::Win32::Foundation::HGLOBAL(hh.0));
            if !p.is_null() {
                let mut v: Vec<u16> = Vec::new();
                let mut q = p as *const u16;
                while *q != 0 {
                    v.push(*q);
                    q = q.add(1);
                }
                out = Some(String::from_utf16_lossy(&v));
                let _ = windows::Win32::System::Memory::GlobalUnlock(windows::Win32::Foundation::HGLOBAL(hh.0));
            }
        }
        let _ = windows::Win32::System::DataExchange::CloseClipboard();
        out
    }
}

pub fn escrever_texto_clipboard(texto: &str) {
    unsafe {
        if windows::Win32::System::DataExchange::OpenClipboard(HWND::default()).is_err() {
            return;
        }
        let _ = windows::Win32::System::DataExchange::EmptyClipboard();
        let wide: Vec<u16> = texto.encode_utf16().chain([0]).collect();
        let bytes = wide.len() * 2;
        if let Ok(h) = windows::Win32::System::Memory::GlobalAlloc(windows::Win32::System::Memory::GMEM_MOVEABLE, bytes) {
            let p = windows::Win32::System::Memory::GlobalLock(h);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, p as *mut u8, bytes);
                let _ = windows::Win32::System::Memory::GlobalUnlock(h);
                let _ = windows::Win32::System::DataExchange::SetClipboardData(13, windows::Win32::Foundation::HANDLE(h.0));
            }
        }
        let _ = windows::Win32::System::DataExchange::CloseClipboard();
    }
}

/// Volume by simulated media keys: [nivel] 0..100, [anterior] tracked by caller.
pub fn enviar_volume(nivel: u32, anterior: u32) {
    const VK_UP: u16 = 0xAF;
    const VK_DOWN: u16 = 0xAE;
    let diff = (nivel as i32 - anterior as i32) / 3;
    if diff == 0 {
        return;
    }
    let vk = if diff > 0 { VK_UP } else { VK_DOWN };
    let n = diff.unsigned_abs().min(33) as usize;
    let mut inputs: Vec<windows::Win32::UI::Input::KeyboardAndMouse::INPUT> = Vec::with_capacity(n * 2);
    for _ in 0..n {
        inputs.push(input_tecla(vk, false));
        inputs.push(input_tecla(vk, true));
    }
    unsafe {
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SendInput(&inputs, std::mem::size_of::<windows::Win32::UI::Input::KeyboardAndMouse::INPUT>() as i32);
    }
}
fn input_tecla(vk: u16, solta: bool) -> windows::Win32::UI::Input::KeyboardAndMouse::INPUT {
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP};
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if solta { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Brightness via gamma ramp (works on most internal displays; the stored
/// preference is authoritative). nivel is 40..100.
pub fn aplicar_brilho(nivel: u32) {
    let f = (nivel.min(100) as f32) / 100.0;
    aplicar_brilho_gamma(f, f, f);
}

/// Per-channel gamma (Control Center brightness + Night Shift warm tint).
pub fn aplicar_brilho_gamma(r: f32, g: f32, b: f32) {
    unsafe {
        let dc = windows::Win32::Graphics::Gdi::GetDC(None);
        let mut arr = [0u16; 768];
        for i in 0..256 {
            arr[i] = ((i as f32) * 257.0 * r.clamp(0.0, 1.0)).min(65535.0) as u16;
            arr[256 + i] = ((i as f32) * 257.0 * g.clamp(0.0, 1.0)).min(65535.0) as u16;
            arr[512 + i] = ((i as f32) * 257.0 * b.clamp(0.0, 1.0)).min(65535.0) as u16;
        }
        let _ = SetDeviceGammaRamp_FFI(dc.0, arr.as_ptr() as *const core::ffi::c_void);
        let _ = windows::Win32::Graphics::Gdi::ReleaseDC(HWND::default(), dc);
    }
}

/// Magnifier glyph (Spotlight / Launchpad search fields).
pub fn desenhar_lupa(rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, cx: f32, cy: f32, esc: f32) {
    use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
    let cor_t = com(|st| st.paleta().texto_dim);
    desenho_cor(rt, cor_t, cx, cy, esc);
}

fn desenho_cor(rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, c: (f32, f32, f32, f32), cx: f32, cy: f32, esc: f32) {
    use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
    use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
    unsafe {
        if let Ok(br) = larpmac_comum::win::desenho::pincel_solido(rt, &larpmac_comum::win::desenho::cor(c)) {
            let _ = rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx - 1.5 * esc, y: cy - 1.5 * esc }, radiusX: 5.0 * esc, radiusY: 5.0 * esc }, &br, 1.7 * esc, None);
            let _ = rt.DrawLine(D2D_POINT_2F { x: cx + 2.0 * esc, y: cy + 2.0 * esc }, D2D_POINT_2F { x: cx + 6.5 * esc, y: cy + 6.5 * esc }, &br, 1.7 * esc, None);
        }
    }
}

/// Any panel currently visible? (Esc handling in the keyboard hook.)
pub fn painel_visivel_qualquer() -> bool {
    let ks: Vec<Painel> = com(|st| st.paineis.keys().copied().collect());
    ks.iter().any(|k| painel_visivel(*k))
}

pub fn agora_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn mouse_pos(hwnd: HWND, l: LPARAM, escala: f32) -> (f32, f32) {
    let _ = hwnd;
    ((l.0 as i16) as f32 / escala, ((l.0 >> 16) as i16) as f32 / escala)
}

pub fn vidro_painel(rt: &ID2D1RenderTarget, st: &Estado, hwnd: HWND, kind: Painel, raio_dip: f32) {
    let (w, h) = rect_cliente(hwnd);
    let esc = st.escala;
    let margem = 16.0 * esc;
    let pal = st.paleta();
    let fundo = st.fundos_painel.get(&kind);
    let rect = Retangulo::novo(margem, margem, (w as f32 - 2.0 * margem).max(0.0), (h as f32 - 2.0 * margem).max(0.0));
    larpmac_comum::win::desenho::desenhar_sombra(rt, rect, raio_dip * esc);
    larpmac_comum::win::desenho::desenhar_vidro(rt, rect, raio_dip * esc, &pal, st.ajustes.vidro_contorno, fundo, Some(&st.luz), st.ajustes.escuro);
}

pub fn rect_painel_conteudo(hwnd: HWND, escala: f32) -> Retangulo {
    let (w, h) = rect_cliente(hwnd);
    let m = 16.0 * escala;
    Retangulo::novo(m, m, (w as f32 - 2.0 * m).max(0.0), (h as f32 - 2.0 * m).max(0.0))
}

// ---------------------------------------------------------------------------
// Exit paths

pub fn pedir_saida(devolver: bool) {
    com(|st| {
        st.saida_devolver = devolver;
    });
    let h = com(|st| st.hwnd_oculta);
    if !h.0.is_null() {
        unsafe {
            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

fn limpar_e_sair(devolver: bool) {
    fechar_paineis(None);
    let (barra, dock, titulo_lig, hook_tec, hook_fg, mesa_hwnds) = com(|st| {
        let m: Vec<HWND> = st.mesa_icones.iter().map(|i| i.hwnd).collect();
        (st.hwnd_barra, st.hwnd_dock, st.titulo_lig.take(), st.hook_teclado.take(), std::mem::take(&mut st.hook_fg), m)
    });
    if let Some(hh) = hook_tec {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx(hh);
        }
    }
    let _ = hook_fg;
    if let Some(lig) = titulo_lig {
        titulo::desligar(lig);
    }
    if devolver {
        com(|st| {
            let mut a = st.ajustes.clone();
            let mut log1 = larpmac_comum::win::registro::aplicar(&mut a, &larpmac_comum::win::registro::lista_esconder(), false);
            let mut _log2 = larpmac_comum::win::registro::aplicar(&mut a, &larpmac_comum::win::registro::lista_crash(), false);
            st.ajustes = a;
            let _ = st.ajustes.salvar();
            log1.clear();
            larpmac_comum::win::registro::avisar_windows();
        });
    }
    esconder::restaurar_explorer();
    for h in mesa_hwnds {
        if !h.0.is_null() {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }
    for h in [barra, dock] {
        if !h.0.is_null() {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Hidden housekeeping window + main()

unsafe extern "system" fn proc_oculta(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            if w.0 == 1 {
                tick_1s();
            } else if w.0 == 2 {
                dock::tick_animacao();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match w.0 as i32 {
                HOTKEY_SAIR_EMERGENCIA => pedir_saida(false),
                HOTKEY_SAIR => pedir_saida(true),
                HOTKEY_SPOTLIGHT => alternar_painel(Painel::Spotlight),
                _ => {}
            }
            LRESULT(0)
        }
        WM_LARPMAC_FG => {
            let (nome, exe) = com(|st| (st.barra_app_nome.clone(), st.barra_app_exe.clone()));
            let _ = (nome, exe);
            barra::atualizar_app_foreground();
            dock::atualizar_se_assinatura_mudou();
            // panels lose to a real foreground app (except the switcher)
            let nosso = com(|st| {
                let fg_exe = st.barra_app_exe.to_ascii_lowercase();
                fg_exe.contains("larpmac")
            });
            if !nosso {
                let vis = com(|st| st.paineis.keys().copied().collect::<Vec<_>>());
                for k in vis {
                    if k != Painel::Troca && painel_visivel(k) {
                        fechar_paineis(None);
                        break;
                    }
                }
            }
            LRESULT(0)
        }
        WM_LARPMAC_RELOAD => {
            recarregar_ajustes();
            barra::atualizar_app_foreground();
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            recarregar_ajustes();
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            if let Some(t) = ler_texto_clipboard() {
                let t = t.trim().to_string();
                if !t.is_empty() && t.len() < 4000 {
                    com(|st| {
                        if st.copiados.first().map(|s| s.as_str()) != Some(t.as_str()) {
                            st.copiados.insert(0, t);
                            st.copiados.truncate(20);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let devolver = com(|st| st.saida_devolver);
            limpar_e_sair(devolver);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn tick_1s() {
    // tray watch: Explorer restarts behind us -> hide again
    let (esconder_tudo, mtime) = com(|st| (st.ajustes.esconder_telas_windows, st.ajustes_mtime));
    if esconder_tudo && esconder::barra_tarefas_visivel() {
        esconder::esconder_barra_tarefas();
        esconder::esconder_icones_mesa();
    }
    // settings file changed by Settings app?
    let novo_mtime = std::fs::metadata(Ajustes::caminho_padrao()).and_then(|m| m.modified()).ok();
    if novo_mtime.is_some() && novo_mtime != mtime {
        recarregar_ajustes();
    }
    dock::atualizar_se_assinatura_mudou();
    barra::atualizar_relogio_se_mudou();
}

fn sincronizar_registro(st: &mut Estado) {
    let mut a = st.ajustes.clone();
    let esc = a.esconder_telas_windows;
    let crash = a.crash_mac;
    let _ = larpmac_comum::win::registro::aplicar(&mut a, &larpmac_comum::win::registro::lista_esconder(), esc);
    let _ = larpmac_comum::win::registro::aplicar(&mut a, &larpmac_comum::win::registro::lista_crash(), crash);
    st.ajustes = a;
    let _ = st.ajustes.salvar();
    st.ajustes_mtime = std::fs::metadata(Ajustes::caminho_padrao()).and_then(|m| m.modified()).ok();
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    // single instance: a second launch just asks the first to reload
    unsafe {
        let nome: Vec<u16> = "Local\\LarpMacShellUnica\0".encode_utf16().collect();
        let m = CreateMutexW_FFI(std::ptr::null(), 0, PCWSTR(nome.as_ptr()));
        if !m.is_invalid() {
            if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
                let classe: Vec<u16> = "LarpMacOculta".encode_utf16().chain([0]).collect();
                if let Ok(alvo) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(PCWSTR(classe.as_ptr()), PCWSTR::null()) {
                    if !alvo.0.is_null() {
                        let _ = PostMessageW(alvo, WM_LARPMAC_RELOAD, WPARAM(0), LPARAM(0));
                    }
                }
                let _ = windows::Win32::Foundation::CloseHandle(m);
                return;
            }
            std::mem::forget(m);
        }
    }

    let escala = escala_sistema();
    com(|st| {
        st.escala = escala;
        st.ajustes_mtime = std::fs::metadata(Ajustes::caminho_padrao()).and_then(|m| m.modified()).ok();
        sincronizar_registro(st);
        st.apps_cache = apps_lista::varrer_apps();
    });

    criar_classe("LarpMacOculta", Some(proc_oculta));
    let oculta = criar_janela("LarpMacOculta", "LarpMac", 0, 0, 10, 10, WINDOW_STYLE(0), WINDOW_EX_STYLE(0), false);
    com(|st| st.hwnd_oculta = oculta);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(oculta, 1, 1000, None);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(oculta, 2, 16, None);
        let _ = windows::Win32::System::DataExchange::AddClipboardFormatListener(oculta);
    }

    // hide the Windows chrome we replace
    com(|st| {
        if st.ajustes.esconder_telas_windows {
            esconder::esconder_barra_tarefas();
            esconder::esconder_icones_mesa();
        }
    });

    mesa::criar_icones();
    barra::criar_barra();
    dock::criar_dock();
    barra::atualizar_app_foreground();

    teclas::instalar();

    // title-bar hook (shared map + WH_GETMESSAGE on the tiny loader)
    if com(|st| st.ajustes.titulos_mac) {
        let lig = titulo::ligar(&dir_bin());
        com(|st| st.titulo_lig = lig);
    }

    // emergency / quit / spotlight hotkeys (Ctrl+Space also in the LL hook)
    unsafe {
        let mod_cas = windows::Win32::UI::Input::KeyboardAndMouse::MOD_CONTROL
            | windows::Win32::UI::Input::KeyboardAndMouse::MOD_ALT
            | windows::Win32::UI::Input::KeyboardAndMouse::MOD_SHIFT;
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey(oculta, HOTKEY_SAIR_EMERGENCIA, mod_cas, 0x7A /* F11 */);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey(oculta, HOTKEY_SAIR, mod_cas, 0x7B /* F12 */);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey(oculta, HOTKEY_SPOTLIGHT, windows::Win32::UI::Input::KeyboardAndMouse::MOD_CONTROL, 0x20 /* Space */);
    }

    notificar("LarpMac", "Bem-vindo ao LarpMac", "Ctrl+Espaço abre a Spotlight. Ctrl+Alt+Shift+F11 traz o Explorer de volta a qualquer momento.");

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = msg.wParam.0;
}

pub fn _manter(handle: HANDLE) -> HANDLE {
    handle
}
pub fn _tipos(_: WINDOW_STYLE, _: WINDOW_EX_STYLE) {}
pub fn _estilos(_: u32) {
    let _ = (WM_CHAR, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_SHOWWINDOW, WM_ERASEBKGND);
}
