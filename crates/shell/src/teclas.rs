//! Low-level keyboard hook + foreground WinEvent hook.
//!
//! The LL hook implements the Mac keyboard model on top of Windows:
//!   Ctrl+Space ....... Spotlight (toggle)
//!   Win (tap) ........ Launchpad (toggle) — Start menu never appears
//!   Ctrl+Up / F3 ..... Mission Control
//!   Alt+Tab .......... LarpMac app switcher (release Alt to confirm)
//!   Win+V ............ clipboard history
//!   Win+Shift+S ...... screenshot app
//!   Win+E / Win+R .... Finder (Explorer replacement entry points)
//!   Win+D ............ hide panels (show desktop)
//!   Esc .............. close panels (when a panel is up)
//! Everything else passes through untouched. No typed content is ever
//! inspected beyond the key codes above, and nothing is logged.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, WINEVENT_OUTOFCONTEXT, HHOOK, KBDLLHOOKSTRUCT, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_LBUTTONDOWN, WM_RBUTTONDOWN,
};
use windows::core::PCWSTR;

use crate::{com, dir_bin, Painel};

const VK_LWIN_: u32 = 0x5B;
const VK_RWIN_: u32 = 0x5C;
const VK_ESC_: u32 = 0x1B;
const VK_SPACE_: u32 = 0x20;
const VK_UP_: u32 = 0x26;
const VK_F3_: u32 = 0x72;
const VK_SHIFT_: u32 = 0x10;
const VK_CONTROL_: u32 = 0x11;
const VK_MENU_: u32 = 0x12;
const VK_V_: u32 = 0x56;
const VK_E_: u32 = 0x45;
const VK_R_: u32 = 0x52;
const VK_D_: u32 = 0x44;
const VK_S_: u32 = 0x53;
const VK_L_: u32 = 0x4C;

thread_local! {
    static WIN_DOWN: Cell<bool> = const { Cell::new(false) };
    static ALT_DOWN: Cell<bool> = const { Cell::new(false) };
    static ALT_TAB_ATIVO: Cell<bool> = const { Cell::new(false) };
}

fn chave_down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

unsafe extern "system" fn proc_teclado(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(None, code, w, l);
    }
    let kb = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
    let vk = kb.vkCode;
    let down_msg = w.0 == WM_KEYDOWN as usize || w.0 == WM_SYSKEYDOWN as usize;
    let up_msg = w.0 == WM_KEYUP as usize || w.0 == WM_SYSKEYUP as usize;
    let is_down = down_msg;
    let is_up = up_msg;

    // Track modifier edges ourselves (GetAsyncKeyState is fine too, but the
    // hook stream is authoritative and avoids races).
    if vk == VK_LWIN_ || vk == VK_RWIN_ {
        if is_down {
            if !WIN_DOWN.with(|f| f.get()) {
                WIN_DOWN.with(|f| f.set(true));
                // tap-to-Launchpad happens on key-up if no chord was used;
                // swallow the whole Win gesture so Start never opens.
                return LRESULT(1);
            }
            return LRESULT(1); // auto-repeat
        }
        if is_up {
            let chord_used = false; // chords below already handled on their own downs
            WIN_DOWN.with(|f| f.set(false));
            if !chord_used {
                // lone Win tap -> Launchpad
                crate::alternar_painel(Painel::Launchpad);
            }
            return LRESULT(1);
        }
    }
    if vk == VK_MENU_ {
        if is_down {
            ALT_DOWN.with(|f| f.set(true));
        }
        if is_up {
            ALT_DOWN.with(|f| f.set(false));
            if ALT_TAB_ATIVO.with(|f| f.get()) {
                ALT_TAB_ATIVO.with(|f| f.set(false));
                crate::paineis::confirmar_troca();
                return LRESULT(1);
            }
        }
    }
    let win = WIN_DOWN.with(|f| f.get());
    let ctrl = chave_down(VK_CONTROL_ as i32);
    let shift = chave_down(VK_SHIFT_ as i32);
    let alt = ALT_DOWN.with(|f| f.get()) || chave_down(VK_MENU_ as i32);

    // Alt+Tab switcher
    if vk == VK_TAB.0 as u32 && alt {
        if is_down {
            if !ALT_TAB_ATIVO.with(|f| f.get()) {
                ALT_TAB_ATIVO.with(|f| f.set(true));
                crate::paineis::abrir_troca();
            } else {
                let backwards = shift;
                com(|st| {
                    if !st.troca.janelas.is_empty() {
                        let n = st.troca.janelas.len();
                        st.troca.sel = if backwards {
                            (st.troca.sel + n - 1) % n
                        } else {
                            (st.troca.sel + 1) % n
                        };
                    }
                });
                if let Some(h) = com(|st| st.paineis.get(&Painel::Troca).copied()) {
                    crate::invalidar(h);
                }
            }
            return LRESULT(1);
        }
        if is_up {
            return LRESULT(1);
        }
    }
    if ALT_TAB_ATIVO.with(|f| f.get()) && (is_down || is_up) {
        // swallow other keys while switching (except the Alt release above)
        if vk != VK_MENU_ {
            return LRESULT(1);
        }
    }

    if is_down {
        // Ctrl+Space -> Spotlight
        if ctrl && !win && vk == VK_SPACE_ {
            crate::alternar_painel(Painel::Spotlight);
            return LRESULT(1);
        }
        // Ctrl+Up / F3 -> Mission Control
        if (ctrl && vk == VK_UP_) || vk == VK_F3_ {
            crate::mostrar_painel(Painel::Missao);
            return LRESULT(1);
        }
        // Win chords
        if win {
            match vk {
                VK_V_ => {
                    crate::alternar_painel(Painel::Copiados);
                    return LRESULT(1);
                }
                VK_E_ => {
                    let _ = crate::apps_lista::lancar_caminho(&dir_bin().join(larpmac_comum::nomes::FINDER_EXE));
                    return LRESULT(1);
                }
                VK_R_ => {
                    crate::alternar_painel(Painel::Spotlight);
                    return LRESULT(1);
                }
                VK_D_ => {
                    crate::fechar_paineis(None);
                    return LRESULT(1);
                }
                VK_S_ if shift => {
                    let _ = crate::apps_lista::lancar_caminho(&dir_bin().join(larpmac_comum::nomes::SCREENSHOT_EXE));
                    return LRESULT(1);
                }
                VK_L_ => {
                    // lock the workstation like Win+L (no swallow needed, but
                    // returning 1 keeps our Launchpad tap from firing)
                    let _ = std::process::Command::new("rundll32.exe").arg("user32.dll,LockWorkStation").spawn();
                    return LRESULT(1);
                }
                _ => {}
            }
        }
        // Esc closes panels (only consumed when a panel is open)
        if vk == VK_ESC_ && crate::painel_visivel_qualquer() {
            crate::fechar_paineis(None);
            return LRESULT(1);
        }
    }
    if is_up && vk == VK_SPACE_ && ctrl {
        return LRESULT(1);
    }
    CallNextHookEx(None, code, w, l)
}

/// Foreground-change callback: posts WM_LARPMAC_FG to the hidden window so
/// the menu bar app name / Dock indicators / panel dismissal stay current.
unsafe extern "system" fn proc_fg(_hook: HWINEVENTHOOK, _ev: u32, _hwnd: HWND, _obj: i32, _child: i32, _tid: u32, _ms: u32) {
    let h = com(|st| st.hwnd_oculta);
    if !h.0.is_null() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(h, crate::WM_LARPMAC_FG, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn instalar() {
    unsafe {
        let hmod = windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc_teclado), windows::Win32::Foundation::HINSTANCE(hmod.0), 0);
        if let Ok(hh) = hook {
            com(|st| st.hook_teclado = Some(hh));
        }
        // EVENT_SYSTEM_FOREGROUND = 0x0003
        let fg = SetWinEventHook(0x0003, 0x0003, None, Some(proc_fg), 0, 0, WINEVENT_OUTOFCONTEXT);
        com(|st| st.hook_fg = fg);
    }
    let _ = (WM_LBUTTONDOWN, WM_RBUTTONDOWN);
    let _ = PCWSTR::null();
    let _ = HHOOK::default();
}
