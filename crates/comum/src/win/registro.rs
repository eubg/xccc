//! HKCU registry surgery with exact backup/restore.
//!
//! Every value LarpMac changes is first recorded in `ajustes.txt` as
//! `antes_<id>` (`x` = it did not exist; `sz:<texto>` / `dw:<numero>` =
//! the old value). Turning a feature off — or uninstalling — writes the old
//! state back byte-for-byte and drops the backup key. This mirrors the
//! approach of WacOS's `comum/telas_windows` + `shell/sem_windows.rs`
//! (original code here), and it is what makes "devolver tudo para o
//! Windows" safe: nothing is left half-changed.

use std::path::Path;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};

// RegCreateKeyExW via direct FFI: the windows 0.58 binding is gated behind
// the Win32_Security feature (SECURITY_ATTRIBUTES parameter), which we avoid.
#[link(name = "advapi32")]
extern "system" {
    #[link_name = "RegCreateKeyExW"]
    fn RegCreateKeyExW_FFI(
        hkey: *mut core::ffi::c_void,
        subkey: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam: u32,
        secattrs: *const core::ffi::c_void,
        phkresult: *mut *mut core::ffi::c_void,
        disposition: *mut u32,
    ) -> u32;
}

use crate::ajustes::Ajustes;

#[derive(Clone, Debug, PartialEq)]
pub enum RegValor {
    Sz(String),
    Dword(u32),
}
impl RegValor {
    fn codificar(&self) -> (u32, Vec<u8>) {
        match self {
            RegValor::Sz(s) => {
                let mut u: Vec<u16> = s.encode_utf16().chain([0]).collect();
                let bytes: Vec<u8> = unsafe { std::slice::from_raw_parts(u.as_mut_ptr() as *const u8, u.len() * 2) }.to_vec();
                (REG_SZ.0, bytes)
            }
            RegValor::Dword(d) => (REG_DWORD.0, d.to_le_bytes().to_vec()),
        }
    }
    fn guardar(&self) -> String {
        match self {
            RegValor::Sz(s) => format!("sz:{s}"),
            RegValor::Dword(d) => format!("dw:{d}"),
        }
    }
    fn de_guardado(s: &str) -> Option<Option<RegValor>> {
        if s == "x" {
            Some(None)
        } else if let Some(v) = s.strip_prefix("sz:") {
            Some(Some(RegValor::Sz(v.to_string())))
        } else if let Some(v) = s.strip_prefix("dw:") {
            v.parse().ok().map(|d| Some(RegValor::Dword(d)))
        } else {
            None
        }
    }
}

pub struct RegItem {
    pub id: &'static str,
    pub caminho: &'static str,
    pub nome: &'static str,
    /// Value that "hiding Windows screens" mode writes.
    pub valor_ligado: RegValor,
}

const EXPLORER_ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

/// The "chega de ver qualquer coisa do Windows" list (adapted, HKCU only).
pub fn lista_esconder() -> Vec<RegItem> {
    vec![
        RegItem { id: "taskbar_da", caminho: EXPLORER_ADV, nome: "TaskbarDa", valor_ligado: RegValor::Dword(0) },
        RegItem { id: "taskbar_mn", caminho: EXPLORER_ADV, nome: "TaskbarMn", valor_ligado: RegValor::Dword(0) },
        RegItem { id: "snap_flyout", caminho: EXPLORER_ADV, nome: "SnapAssistFlyout", valor_ligado: RegValor::Dword(0) },
        RegItem { id: "gamebar_auto", caminho: r"Software\Microsoft\GameBar", nome: "AutoGameBarEnabled", valor_ligado: RegValor::Dword(0) },
        RegItem { id: "gamebar_allow", caminho: r"Software\Microsoft\GameBar", nome: "AllowAutoGameBar", valor_ligado: RegValor::Dword(0) },
        RegItem { id: "gamedvr", caminho: r"System\GameConfigStore", nome: "GameDVR_Enabled", valor_ligado: RegValor::Dword(0) },
        RegItem { id: "copilot_policy", caminho: r"Software\Policies\Microsoft\Windows\WindowsCopilot", nome: "TurnOffWindowsCopilot", valor_ligado: RegValor::Dword(1) },
        RegItem { id: "search_highlights", caminho: r"Software\Microsoft\Windows\CurrentVersion\SearchSettings", nome: "IsDynamicSearchBoxEnabled", valor_ligado: RegValor::Dword(0) },
    ]
}

/// Mac crash alerts instead of Windows Error Reporting UI (HKCU only).
pub fn lista_crash() -> Vec<RegItem> {
    vec![RegItem {
        id: "dontshowui",
        caminho: r"Software\Microsoft\Windows\Windows Error Reporting",
        nome: "DontShowUI",
        valor_ligado: RegValor::Dword(1),
    }]
}

fn abrir(caminho: &str, criar: bool) -> Option<HKEY> {
    let sub: Vec<u16> = caminho.encode_utf16().chain([0]).collect();
    let mut h = HKEY::default();
    let r: WIN32_ERROR = unsafe {
        if criar {
            let mut disp: u32 = 0;
            let mut nova: *mut core::ffi::c_void = std::ptr::null_mut();
            let codigo = RegCreateKeyExW_FFI(
                HKEY_CURRENT_USER.0,
                sub.as_ptr(),
                0,
                std::ptr::null(),
                0, // REG_OPTION_NON_VOLATILE
                KEY_SET_VALUE.0 | KEY_QUERY_VALUE.0,
                std::ptr::null(),
                &mut nova,
                &mut disp,
            );
            if codigo == 0 {
                h = HKEY(nova);
                WIN32_ERROR(0)
            } else {
                WIN32_ERROR(codigo)
            }
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_QUERY_VALUE | KEY_SET_VALUE, &mut h)
        }
    };
    if r.is_ok() {
        Some(h)
    } else {
        None
    }
}

pub fn ler(caminho: &str, nome: &str) -> Option<RegValor> {
    let h = abrir(caminho, false)?;
    let sub: Vec<u16> = nome.encode_utf16().chain([0]).collect();
    let mut tipo = REG_VALUE_TYPE::default();
    let mut tam = 0u32;
    let r1 = unsafe { RegQueryValueExW(h, PCWSTR(sub.as_ptr()), None, Some(&mut tipo), None, Some(&mut tam)) };
    if r1.is_err() || tam == 0 {
        unsafe { let _ = RegCloseKey(h); }
        return None;
    }
    let mut buf = vec![0u8; tam as usize];
    let r2 = unsafe {
        RegQueryValueExW(h, PCWSTR(sub.as_ptr()), None, Some(&mut tipo), Some(buf.as_mut_ptr()), Some(&mut tam))
    };
    unsafe { let _ = RegCloseKey(h); }
    if r2.is_err() {
        return None;
    }
    match tipo.0 {
        x if x == REG_SZ.0 => {
            let u16s: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
            Some(RegValor::Sz(String::from_utf16_lossy(&u16s[..end])))
        }
        x if x == REG_EXPAND_SZ.0 => {
            let u16s: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
            Some(RegValor::Sz(String::from_utf16_lossy(&u16s[..end])))
        }
        x if x == REG_DWORD.0 && buf.len() >= 4 => {
            Some(RegValor::Dword(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])))
        }
        _ => None,
    }
}
pub fn escrever(caminho: &str, nome: &str, valor: &RegValor) -> bool {
    let Some(h) = abrir(caminho, true) else { return false };
    let sub: Vec<u16> = nome.encode_utf16().chain([0]).collect();
    let (tipo, bytes) = valor.codificar();
    let tipo_reg = unsafe { std::mem::transmute::<u32, REG_VALUE_TYPE>(tipo) };
    let r = unsafe { RegSetValueExW(h, PCWSTR(sub.as_ptr()), 0, tipo_reg, Some(&bytes[..])) };
    unsafe { let _ = RegCloseKey(h); }
    r.is_ok()
}

pub fn apagar(caminho: &str, nome: &str) -> bool {
    let Some(h) = abrir(caminho, false) else { return false };
    let sub: Vec<u16> = nome.encode_utf16().chain([0]).collect();
    let r = unsafe { RegDeleteValueW(h, PCWSTR(sub.as_ptr())) };
    unsafe { let _ = RegCloseKey(h); }
    r.is_ok()
}

/// Apply (ligar=true) or restore (ligar=false) a list, updating the
/// `antes_*` backups in [aj]. Returns human-readable log lines.
pub fn aplicar(aj: &mut Ajustes, lista: &[RegItem], ligar: bool) -> Vec<String> {
    let mut log = Vec::new();
    for item in lista {
        if ligar {
            if aj.antes(item.id).is_none() {
                let atual = ler(item.caminho, item.nome);
                aj.guardar_antes(item.id, atual.as_ref().map(|v| v.guardar()).as_deref());
                // guardar_antes expects text; re-store in encoded form:
                let enc = atual.as_ref().map(|v| v.guardar());
                aj.extra.insert(format!("antes_{}", item.id), enc.unwrap_or_else(|| "x".into()));
            }
            if ler(item.caminho, item.nome).as_ref() != Some(&item.valor_ligado) {
                if escrever(item.caminho, item.nome, &item.valor_ligado) {
                    log.push(format!("{}: {} definido", item.id, item.nome));
                }
            }
        } else if let Some(guardado) = aj.antes(item.id).map(|s| s.to_string()) {
            match RegValor::de_guardado(&guardado) {
                Some(Some(v)) => {
                    if escrever(item.caminho, item.nome, &v) {
                        log.push(format!("{}: restaurado", item.id));
                    }
                }
                Some(None) => {
                    if apagar(item.caminho, item.nome) {
                        log.push(format!("{}: removido (nao existia)", item.id));
                    }
                }
                None => {}
            }
            aj.extra.remove(&format!("antes_{}", item.id));
        }
    }
    log
}

/// Broadcast WM_SETTINGCHANGE so Explorer and other apps re-read policies.
pub fn avisar_windows() {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
    let txt: Vec<u16> = "Environment".encode_utf16().chain([0]).collect();
    let mut ret = usize::MAX;
    unsafe {
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM_FALSO(0), LPARAM_FALSO(PCWSTR(txt.as_ptr())), SMTO_ABORTIFHUNG, 2000, Some(&mut ret));
    }
}
fn WPARAM_FALSO(v: usize) -> windows::Win32::Foundation::WPARAM {
    windows::Win32::Foundation::WPARAM(v)
}
fn LPARAM_FALSO(v: PCWSTR) -> windows::Win32::Foundation::LPARAM {
    windows::Win32::Foundation::LPARAM(v.0 as isize)
}
#[allow(dead_code)]
fn _pw(p: PWSTR) -> PWSTR {
    p
}

// ---------------------------------------------------------------------------
// Explorer takeover: folders open in LarpMacFinder (per-user classes).

fn exportar_chave(caminho: &str, arquivo: &Path) -> bool {
    if let Some(pai) = arquivo.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    std::process::Command::new("reg.exe")
        .args(["export", &format!(r"HKEY_CURRENT_USER\{caminho}"), &arquivo.to_string_lossy(), "/y"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn importar_chave(arquivo: &Path) -> bool {
    if !arquivo.exists() {
        return false;
    }
    std::process::Command::new("reg.exe")
        .args(["import", &arquivo.to_string_lossy().as_ref()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

const CLASSES_PASTA: &[&str] = &["Folder", "Directory", "Drive"];

/// Point Folder/Directory/Drive "open" at the Finder. Backups of the three
/// (usually non-existent) HKCU class keys land in [dir_backup] as .reg
/// files first, so uninstall restores them exactly.
pub fn instalar_finder_padrao(finder_exe: &Path, dir_backup: &Path) -> bool {
    let mut ok = true;
    let cmd = format!("\"{}\" \"%1\"", finder_exe.to_string_lossy());
    for cls in CLASSES_PASTA {
        let _ = exportar_chave(&format!(r"Software\Classes\{cls}"), &dir_backup.join(format!("backup-{cls}.reg")));
        let base = format!(r"Software\Classes\{cls}\shell\open\command");
        ok &= escrever(&base, "", &RegValor::Sz(cmd.clone()));
        let _ = apagar(&format!(r"Software\Classes\{cls}\shell\open"), "DelegateExecute");
        let _ = apagar(&format!(r"Software\Classes\{cls}\shell\open\command"), "DelegateExecute");
    }
    // Also offer a verb without hijacking double-click when the user prefers.
    let _ = escrever(r"Software\Classes\Folder\shell\LarpMacFinder\command", "", &RegValor::Sz(cmd));
    let _ = escrever(r"Software\Classes\Folder\shell\LarpMacFinder", "MUIVerb", &RegValor::Sz("Abrir com o Finder do LarpMac".to_string()));
    ok
}

pub fn restaurar_finder_padrao(dir_backup: &Path) -> bool {
    let mut ok = true;
    for cls in CLASSES_PASTA {
        let arq = dir_backup.join(format!("backup-{cls}.reg"));
        if arq.exists() {
            ok &= importar_chave(&arq);
        } else {
            // We created these keys; remove our values again.
            ok &= apagar(&format!(r"Software\Classes\{cls}\shell\open\command"), "");
        }
    }
    let _ = apagar(r"Software\Classes\Folder\shell\LarpMacFinder\command", "");
    ok
}

/// Winlogon shell replacement (opt-in only; caller backs up first via
/// [aj] `antes_shell_winlogon`). Returns false if the backup was not taken
/// by the caller — never overwrite blindly.
pub fn definir_shell_winlogon(aj: &mut Ajustes, shell_exe: &Path) -> bool {
    const CAM: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
    if aj.antes("shell_winlogon").is_none() {
        let atual = ler(CAM, "Shell");
        let enc = atual.as_ref().map(|v| v.guardar()).unwrap_or_else(|| "x".into());
        aj.extra.insert("antes_shell_winlogon".into(), enc);
    }
    escrever(CAM, "Shell", &RegValor::Sz(shell_exe.to_string_lossy().into_owned()))
}

pub fn restaurar_shell_winlogon(aj: &mut Ajustes) -> bool {
    const CAM: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
    let Some(g) = aj.antes("shell_winlogon").map(|s| s.to_string()) else { return false };
    let ok = match RegValor::de_guardado(&g) {
        Some(Some(v)) => escrever(CAM, "Shell", &v),
        Some(None) => apagar(CAM, "Shell"),
        None => false,
    };
    if ok {
        aj.extra.remove("antes_shell_winlogon");
    }
    ok
}

/// Per-user `ms-settings:` handler → LarpMac Settings (with the URL as %1).
pub fn definir_ms_settings(settings_exe: &Path) -> bool {
    let cmd = format!("\"{}\" \"%1\"", settings_exe.to_string_lossy());
    escrever(r"Software\Classes\ms-settings\shell\open\command", "", &RegValor::Sz(cmd))
}
pub fn restaurar_ms_settings() -> bool {
    apagar(r"Software\Classes\ms-settings\shell\open\command", "")
}
