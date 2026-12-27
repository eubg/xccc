//! Hide/show the real Explorer chrome: taskbar + desktop icons.
//! Everything shown again goes back exactly as it was (the Shell_TrayWnd
//! and SysListView32 are simply shown; if Explorer died we relaunch it).

use std::cell::RefCell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, FindWindowExW, FindWindowW, ShowWindow, SW_HIDE, SW_SHOW,
};

thread_local! {
    static ACHADA: RefCell<Option<HWND>> = const { RefCell::new(None) };
}

unsafe extern "system" fn enum_filho(hwnd: HWND, l: LPARAM) -> BOOL {
    let alvo = l.0 as *const u16;
    let classe = larpmac_comum::win::dwm::titulo_classe(hwnd);
    let mut wide: Vec<u16> = classe.encode_utf16().chain([0]).collect();
    if wide.as_ptr() == alvo {
        ACHADA.with(|a| *a.borrow_mut() = Some(hwnd));
        return BOOL::from(false);
    }
    // compare by string equality instead of pointer (l is a PCWSTR to a buffer)
    let alvo_str = unsafe {
        let mut v = Vec::new();
        let mut p = alvo;
        while *p != 0 {
            v.push(*p);
            p = p.add(1);
        }
        String::from_utf16_lossy(&v)
    };
    if classe == alvo_str {
        ACHADA.with(|a| *a.borrow_mut() = Some(hwnd));
        return BOOL::from(false);
    }
    let _ = &mut wide;
    BOOL::from(true)
}

fn filho_por_classe(pai: HWND, classe: &str) -> Option<HWND> {
    ACHADA.with(|a| *a.borrow_mut() = None);
    let wide: Vec<u16> = classe.encode_utf16().chain([0]).collect();
    unsafe {
        let _ = EnumChildWindows(pai, Some(enum_filho), LPARAM(wide.as_ptr() as isize));
    }
    ACHADA.with(|a| *a.borrow())
}

fn janela_classe(classe: &str) -> Option<HWND> {
    let wide: Vec<u16> = classe.encode_utf16().chain([0]).collect();
    let Ok(h) = (unsafe { FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null()) }) else { return None };
    if h.0.is_null() {
        None
    } else {
        Some(h)
    }
}

fn mostrar(h: Option<HWND>, visivel: bool) {
    if let Some(hh) = h {
        unsafe {
            let _ = ShowWindow(hh, if visivel { SW_SHOW } else { SW_HIDE });
        }
    }
}

pub fn esconder_barra_tarefas() {
    mostrar(janela_classe("Shell_TrayWnd"), false);
    mostrar(janela_classe("Shell_SecondaryTrayWnd"), false);
}

pub fn mostrar_barra_tarefas() {
    mostrar(janela_classe("Shell_TrayWnd"), true);
    mostrar(janela_classe("Shell_SecondaryTrayWnd"), true);
    if janela_classe("Shell_TrayWnd").is_none() {
        // Explorer is gone (or was replaced as Winlogon shell): bring it back.
        let _ = crate::apps_lista::lancar_caminho(std::path::Path::new("explorer.exe"));
    }
}

/// The desktop icon list inside Progman → SHELLDLL_DefView → SysListView32.
fn icones_mesa() -> Option<HWND> {
    let desktop = janela_classe("Progman")?;
    let defview = filho_por_classe(desktop, "SHELLDLL_DefView")?;
    filho_por_classe(defview, "SysListView32")
}

pub fn esconder_icones_mesa() {
    mostrar(icones_mesa(), false);
}
pub fn mostrar_icones_mesa() {
    mostrar(icones_mesa(), true);
}

pub fn restaurar_explorer() {
    mostrar_barra_tarefas();
    mostrar_icones_mesa();
}

/// True when the Windows taskbar is visible while it should be hidden
/// (Explorer restarted behind our back) — the 1s housekeeping timer calls
/// this and re-hides.
pub fn barra_tarefas_visivel() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    match janela_classe("Shell_TrayWnd") {
        Some(h) => unsafe { IsWindowVisible(h).as_bool() },
        None => false,
    }
}

/// Find any child window of a given class (used for tray/clock areas).
pub fn buscar_filho(pai: HWND, classe: &str) -> Option<HWND> {
    let _ = unsafe { FindWindowExW(pai, HWND::default(), PCWSTR::null(), PCWSTR::null()) };
    filho_por_classe(pai, classe)
}
