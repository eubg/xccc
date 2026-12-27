//! App discovery and launching, top-level window enumeration.
//! Used by the Dock, Spotlight, Launchpad, Mission Control and the switcher.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, GW_OWNER, IsWindowVisible,
    GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};
use windows::Win32::UI::Shell::ShellExecuteW;

#[derive(Clone, Debug)]
pub struct AppLista {
    pub nome: String,
    pub caminho: PathBuf,
}

pub fn dir_do_exe() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    let p = PathBuf::from(String::from_utf16_lossy(&buf));
    p.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

pub fn nome_amigavel(stem: &str) -> String {
    match stem {
        "LarpMacFinder" => "Finder".into(),
        "LarpMacSettings" => "Ajustes do Sistema".into(),
        "LarpMacTerminal" => "Terminal".into(),
        "LarpMacCalculator" => "Calculadora".into(),
        "LarpMacNotes" => "Notas".into(),
        "LarpMacActivityMonitor" => "Monitor de Atividade".into(),
        "LarpMacClock" => "Relógio".into(),
        "LarpMacCalendar" => "Calendário".into(),
        "LarpMacWeather" => "Tempo".into(),
        "LarpMacPhotos" => "Fotos".into(),
        "LarpMacPreview" => "Preview".into(),
        "LarpMacTextEdit" => "TextEdit".into(),
        "LarpMacMusic" => "Música".into(),
        "LarpMacReminders" => "Lembretes".into(),
        "LarpMacContacts" => "Contatos".into(),
        "LarpMacAppStore" => "App Store".into(),
        "LarpMacForceQuit" => "Forçar Saída".into(),
        "LarpMacScreenshot" => "Captura de Tela".into(),
        "LarpMacMaps" => "Mapas".into(),
        "LarpMacSafari" => "Safari".into(),
        "LarpMacShell" => "LarpMac".into(),
        other => other.to_string(),
    }
}

fn varrer_lnks(dir: &Path, out: &mut Vec<AppLista>, profundidade: u32) {
    if profundidade == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            varrer_lnks(&p, out, profundidade - 1);
        } else if p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) {
            let nome = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !nome.is_empty() {
                out.push(AppLista { nome, caminho: p });
            }
        }
    }
}

/// All launchable apps: our own binaries first, then Start-Menu shortcuts,
/// then top-level Program Files executables.
pub fn varrer_apps() -> Vec<AppLista> {
    let mut out: Vec<AppLista> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // ours
    let bin = dir_do_exe();
    if let Ok(rd) = std::fs::read_dir(&bin) {
        let mut proprios: Vec<PathBuf> = rd.flatten().map(|e| e.path())
            .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false)
                && p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase().starts_with("larpmac")).unwrap_or(false))
            .collect();
        proprios.sort();
        for p in proprios {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if stem.eq_ignore_ascii_case("LarpMacShell") || stem.eq_ignore_ascii_case("LarpMacSetup") || stem.eq_ignore_ascii_case("LarpMacGancho") { continue; }
            seen.insert(p.clone());
            out.push(AppLista { nome: nome_amigavel(&stem), caminho: p });
        }
    }
    // Start Menu shortcuts (launch the .lnk itself — no resolution needed)
    if let Ok(appdata) = std::env::var("APPDATA") {
        varrer_lnks(&PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"), &mut out, 3);
    }
    if let Ok(pd) = std::env::var("ProgramData") {
        varrer_lnks(&PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"), &mut out, 3);
    }
    // Program Files (2 levels)
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            for lvl1 in std::fs::read_dir(&base).into_iter().flatten().flatten() {
                let d = lvl1.path();
                if !d.is_dir() { continue; }
                for lvl2 in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let p = lvl2.path();
                    if p.is_dir() { continue; }
                    let nome = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let low = nome.to_ascii_lowercase();
                    if p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false)
                        && !low.contains("uninstall") && !seen.contains(&p) {
                        seen.insert(p.clone());
                        out.push(AppLista { nome, caminho: p });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()));
    out
}

pub fn lancar_caminho(caminho: &Path) -> bool {
    let wide: Vec<u16> = caminho.to_string_lossy().encode_utf16().chain([0]).collect();
    let r = unsafe { ShellExecuteW(None, PCWSTR::from_raw(&[0u16][0] as *const u16), PCWSTR(wide.as_ptr()), PCWSTR::null(), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW) };
    (r.0 as isize) > 32
}
pub fn abrir_url(url: &str) -> bool {
    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
    let open: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    let r = unsafe { ShellExecuteW(None, PCWSTR(open.as_ptr()), PCWSTR(wide.as_ptr()), PCWSTR::null(), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW) };
    (r.0 as isize) > 32
}

pub fn exe_de_pid(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, windows::Win32::Foundation::BOOL(0), pid) else { return String::new() };
        let mut buf = vec![0u16; 1024];
        let mut tam = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut tam);
        let _ = windows::Win32::Foundation::CloseHandle(h);
        if r.is_err() {
            return String::new();
        }
        buf.truncate(tam as usize);
        String::from_utf16_lossy(&buf)
    }
}

pub fn titulo_janela(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    buf.truncate(n.max(0) as usize);
    String::from_utf16_lossy(&buf)
}

pub fn classe_janela(hwnd: HWND) -> String {
    larpmac_comum::win::dwm::titulo_classe(hwnd)
}

#[derive(Clone)]
pub struct JanelaTopo {
    pub hwnd: HWND,
    pub pid: u32,
    pub titulo: String,
    pub exe: String,
}

thread_local! {
    static COLETA: RefCell<Vec<JanelaTopo>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn enum_proc(hwnd: HWND, _l: LPARAM) -> windows::Win32::Foundation::BOOL {
    let próprio = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
    let ok = (|| -> bool {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if !GetWindow(hwnd, GW_OWNER).unwrap_or_default().0.is_null() {
            return false;
        }
        let est = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if est & (WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 || pid == próprio {
            return false;
        }
        let cls = classe_janela(hwnd);
        if cls.is_empty() || cls.starts_with("LarpMac") {
            return false;
        }
        if matches!(cls.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW" | "DV2ControlHost" | "Windows.UI.Core.CoreWindow") {
            return false;
        }
        let titulo = titulo_janela(hwnd);
        if titulo.trim().is_empty() {
            return false;
        }
        let exe = exe_de_pid(pid);
        COLETA.with(|c| c.borrow_mut().push(JanelaTopo { hwnd, pid, titulo, exe: exe.clone() }));
        let _ = exe;
        true
    })();
    let _ = ok;
    windows::Win32::Foundation::BOOL::from(true)
}

pub fn janelas_topo() -> Vec<JanelaTopo> {
    COLETA.with(|c| c.borrow_mut().clear());
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(0));
    }
    COLETA.with(|c| c.borrow().clone())
}

pub fn retangulo(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut r).ok()?;
    }
    Some(r)
}

/// Running processes as (exe file name lower-cased, friendly name).
/// Used by the Dock (running indicators) and the app switcher.
pub fn processos_rodando() -> Vec<(String, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut out: Vec<(String, String)> = Vec::new();
    unsafe {
        let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(s) => s,
            Err(_) => return out,
        };
        let mut e = PROCESSENTRY32W::default();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let nome: Vec<u16> = e.szExeFile.iter().take_while(|&&c| c != 0).copied().collect();
            let nome = String::from_utf16_lossy(&nome);
            if !nome.is_empty() {
                let stem = nome.trim_end_matches(".exe").trim_end_matches(".EXE");
                out.push((nome.to_ascii_lowercase(), nome_amigavel(stem)));
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    out
}

pub fn fechar_janelas_do_exe(exe_lower_path_contains: &str) {
    for j in janelas_topo() {
        if j.exe.to_ascii_lowercase().contains(exe_lower_path_contains) {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(j.hwnd, windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, windows::Win32::Foundation::WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn focar_janela(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_RESTORE);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
    }
}
