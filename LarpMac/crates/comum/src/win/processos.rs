//! Process / top-level window enumeration shared by the small apps
//! (Activity Monitor, Force Quit) — the shell keeps its own richer copy.

use std::cell::RefCell;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
    GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};
use windows::core::PWSTR;

#[derive(Clone, Debug)]
pub struct ProcessoInfo {
    pub pid: u32,
    pub nome: String,
    pub exe: String,
    pub caminho: String,
}

pub fn processos() -> Vec<ProcessoInfo> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W::default();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let nome: Vec<u16> = e.szExeFile.iter().take_while(|&&c| c != 0).copied().collect();
            let caminho = exe_de_pid(e.th32ProcessID);
            out.push(ProcessoInfo {
                pid: e.th32ProcessID,
                nome: String::from_utf16_lossy(&nome),
                exe: caminho.clone(),
                caminho,
            });
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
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
        let _ = CloseHandle(h);
        if r.is_err() {
            return String::new();
        }
        buf.truncate(tam as usize);
        String::from_utf16_lossy(&buf)
    }
}

pub fn encerrar_pid(pid: u32) -> bool {
    if pid == 0 || pid == unsafe { windows::Win32::System::Threading::GetCurrentProcessId() } {
        return false;
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE, windows::Win32::Foundation::BOOL(0), pid) else { return false };
        let r = TerminateProcess(h, 1);
        let _ = CloseHandle(h);
        r.is_ok()
    }
}

#[derive(Clone)]
pub struct JanelaInfo {
    pub hwnd: HWND,
    pub pid: u32,
    pub titulo: String,
    pub exe: String,
}

thread_local! {
    static COLETA: RefCell<Vec<JanelaInfo>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn enum_proc(hwnd: HWND, _l: LPARAM) -> windows::Win32::Foundation::BOOL {
    let ok = (|| -> bool {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if !GetWindow(hwnd, GW_OWNER).unwrap_or_default().0.is_null() {
            return false;
        }
        let est = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if est & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return false;
        }
        let mut buf = vec![0u16; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        buf.truncate(n.max(0) as usize);
        let titulo = String::from_utf16_lossy(&buf);
        if titulo.trim().is_empty() {
            return false;
        }
        let exe = exe_de_pid(pid);
        COLETA.with(|c| c.borrow_mut().push(JanelaInfo { hwnd, pid, titulo, exe }));
        true
    })();
    let _ = ok;
    windows::Win32::Foundation::BOOL(1)
}

pub fn janelas_topo() -> Vec<JanelaInfo> {
    COLETA.with(|c| c.borrow_mut().clear());
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(0));
    }
    COLETA.with(|c| c.borrow().clone())
}

pub fn focar(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_RESTORE);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
    }
}

pub fn retangulo(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut r).ok()?;
    }
    Some(r)
}

pub fn fechar_janela(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, windows::Win32::Foundation::WPARAM(0), LPARAM(0));
    }
}
