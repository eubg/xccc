//! Title-bar hook registration (shell side).
//!
//! Creates the shared-memory map `Local\LarpMacGanchoMapa1` telling the tiny
//! loader DLLs where the *current* real DLLs live, then installs a
//! WH_GETMESSAGE hook on the loader. Windows loads the loader into every
//! GUI process; the loader reads the map, LoadLibrarys `LarpMacWindow.dll`
//! and forwards hook messages to its `GetMsgProc`. Replacing the real DLL
//! never consumes a hook slot (max ~32 per logon) — bump `gen` instead.
//! (Same mechanism as WacOS's gancho/janelas pair; original code here.)

use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::{
    MapViewOfFile, UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};

#[link(name = "kernel32")]
extern "system" {
    #[link_name = "CreateFileMappingW"]
    fn CreateFileMappingW_FFI(hfile: HANDLE, lp_attributes: *const core::ffi::c_void, fl_protect: u32, max_high: u32, max_low: u32, lpname: PCWSTR) -> HANDLE;
}
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, HHOOK, WH_GETMESSAGE,
};
use windows::core::PCWSTR;

use larpmac_comum::nomes;

#[repr(C)]
struct GanchoMapa {
    tamanho: u32,
    gen: i32,
    real64: [u16; 520],
    real32: [u16; 520],
    gancho32: [u16; 520],
}

pub struct LigacaoTitulo {
    hook: HHOOK,
    mapa_handle: HANDLE,
    mapa_view: *mut GanchoMapa,
    hmod_loader: HMODULE,
}
// The view pointer is only touched on the shell's UI thread.
unsafe impl Send for LigacaoTitulo {}

fn para_wide_buf(s: &str, buf: &mut [u16; 520]) {
    for (i, u) in s.encode_utf16().take(519).enumerate() {
        buf[i] = u;
    }
}

pub fn ligar(dir_bin: &Path) -> Option<LigacaoTitulo> {
    unsafe {
        let nome: Vec<u16> = nomes::HOOK_MAP_NAME.encode_utf16().chain([0]).collect();
        let sz = std::mem::size_of::<GanchoMapa>() as u32;
        let handle = CreateFileMappingW_FFI(HANDLE(-1isize as *mut core::ffi::c_void), std::ptr::null(), PAGE_READWRITE.0, 0, sz, PCWSTR(nome.as_ptr()));
        if handle.is_invalid() {
            return None;
        }
        let view_v = MapViewOfFile(handle, windows::Win32::System::Memory::FILE_MAP_WRITE, 0, 0, sz as usize);
        if view_v.Value.is_null() {
            let _ = CloseHandle(handle);
            return None;
        }
        let view = view_v.Value as *mut GanchoMapa;
        let cam64 = dir_bin.join(nomes::TITLEBAR_DLL64);
        let cam32 = dir_bin.join(nomes::TITLEBAR_DLL32);
        let gan32 = dir_bin.join(nomes::HOOK_LOADER32);
        (*view).tamanho = sz;
        (*view).gen = 1;
        para_wide_buf(&cam64.to_string_lossy(), &mut (*view).real64);
        let s32 = if cam32.exists() { cam32.to_string_lossy().into_owned() } else { String::new() };
        para_wide_buf(&s32, &mut (*view).real32);
        let sg32 = if gan32.exists() { gan32.to_string_lossy().into_owned() } else { String::new() };
        para_wide_buf(&sg32, &mut (*view).gancho32);

        let loader = dir_bin.join(nomes::HOOK_LOADER64);
        if !loader.exists() {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut core::ffi::c_void });
            let _ = CloseHandle(handle);
            return None;
        }
        let lw: Vec<u16> = loader.to_string_lossy().encode_utf16().chain([0]).collect();
        let hmod = LoadLibraryW(PCWSTR(lw.as_ptr())).ok()?;
        let proc_name = b"GetMsgProc\0";
        let proc_addr = GetProcAddress(hmod, windows::core::PCSTR(proc_name.as_ptr()));
        if proc_addr.is_none() {
            let _ = windows::Win32::Foundation::FreeLibrary(hmod);
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut core::ffi::c_void });
            let _ = CloseHandle(handle);
            return None;
        }
        type HookProc = unsafe extern "system" fn(i32, windows::Win32::Foundation::WPARAM, windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT;
        let proc_fn: HookProc = std::mem::transmute(proc_addr.unwrap());
        let _ = GetCurrentProcess();
        let hook = SetWindowsHookExW(WH_GETMESSAGE, Some(proc_fn), HINSTANCE(hmod.0), 0).ok()?;
        Some(LigacaoTitulo { hook, mapa_handle: handle, mapa_view: view, hmod_loader: hmod })
    }
}

/// Bump the generation so every injected loader reloads the current DLL
/// (used after an update or when toggling title bars back on).
pub fn recarregar(lig: &LigacaoTitulo) {
    unsafe {
        if !lig.mapa_view.is_null() {
            (*lig.mapa_view).gen = (*lig.mapa_view).gen.wrapping_add(1);
            // volatile-ish store so loaders see it promptly
            std::ptr::write_volatile(std::ptr::addr_of_mut!((*lig.mapa_view).gen), (*lig.mapa_view).gen);
        }
    }
}

pub fn desligar(lig: LigacaoTitulo) {
    unsafe {
        let _ = UnhookWindowsHookEx(lig.hook);
        if !lig.mapa_view.is_null() {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: lig.mapa_view as *mut core::ffi::c_void });
        }
        let _ = CloseHandle(lig.mapa_handle);
        let _ = windows::Win32::Foundation::FreeLibrary(lig.hmod_loader);
    }
}

pub fn _call_next(hook: HHOOK, code: i32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
    unsafe { CallNextHookEx(hook, code, w, l) }
}
