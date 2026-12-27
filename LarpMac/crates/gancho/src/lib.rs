//! LarpMacGancho.dll — the tiny, *fixed* hook loader.
//!
//! Windows caches at most ~32 hook DLLs per logon session, so the design
//! (the same mechanism WacOS uses) is: this loader never changes. It opens
//! the shared-memory map `Local\LarpMacGanchoMapa1`, reads where the
//! *current* real DLL (`LarpMacWindow.dll`) lives and a generation counter,
//! LoadLibrarys it, and forwards every hook message to its `GetMsgProc`.
//! Updating or toggling title bars just bumps the generation — no new hook
//! slots are ever consumed. Original code here.

#![allow(non_snake_case)]

use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, HMODULE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS, FILE_MAP_READ, FILE_MAP_WRITE,
};
use windows::Win32::UI::WindowsAndMessaging::CallNextHookEx;
use windows::core::PCWSTR;

const MAP_NAME_W: [u16; 32] = [
    'L' as u16, 'o' as u16, 'c' as u16, 'a' as u16, 'l' as u16, '\\' as u16, 'L' as u16, 'a' as u16, 'r' as u16, 'p' as u16,
    'M' as u16, 'a' as u16, 'c' as u16, 'G' as u16, 'a' as u16, 'n' as u16, 'c' as u16, 'h' as u16, 'o' as u16, 'M' as u16,
    'a' as u16, 'p' as u16, 'a' as u16, '1' as u16, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[repr(C)]
struct GanchoMapa {
    tamanho: u32,
    gen: i32,
    real64: [u16; 520],
    real32: [u16; 520],
    gancho32: [u16; 520],
}

type HookProc = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

static mut HINST: HINSTANCE = HINSTANCE(std::ptr::null_mut());
static mut REAL_MOD: HMODULE = HMODULE(std::ptr::null_mut());
static mut REAL_PROC: Option<HookProc> = None;
static mut GEN_ATUAL: i32 = i32::MIN;

#[no_mangle]
pub extern "system" fn DllMain(hinst: HINSTANCE, _reason: u32, _reserved: *mut core::ffi::c_void) -> i32 {
    unsafe {
        HINST = hinst;
    }
    1 // TRUE
}

fn mapa() -> Option<(*const GanchoMapa, HANDLE)> {
    unsafe {
        let nome = PCWSTR(MAP_NAME_W.as_ptr());
        let h = OpenFileMappingW(FILE_MAP_READ.0 | FILE_MAP_WRITE.0, windows::Win32::Foundation::BOOL(0), nome).ok()?;
        let sz = std::mem::size_of::<GanchoMapa>();
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, sz);
        if view.Value.is_null() {
            let _ = CloseHandle(h);
            return None;
        }
        Some((view.Value as *const GanchoMapa, h))
    }
}

fn fechar_mapa(ptr: *const GanchoMapa, h: HANDLE) {
    unsafe {
        let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: ptr as *mut core::ffi::c_void });
        let _ = CloseHandle(h);
    }
}

/// (Re)load the real DLL if the generation changed or it isn't loaded.
/// Returns the current real hook proc, if any.
fn real_proc() -> Option<HookProc> {
    unsafe {
        let (view, h) = mapa()?;
        let gen = std::ptr::read_volatile(std::ptr::addr_of!((*view).gen));
        let tamanho = std::ptr::read_volatile(std::ptr::addr_of!((*view).tamanho));
        if tamanho as usize != std::mem::size_of::<GanchoMapa>() {
            fechar_mapa(view, h);
            return None;
        }
        if gen == GEN_ATUAL && REAL_PROC.is_some() {
            fechar_mapa(view, h);
            return REAL_PROC;
        }
        // pick the path for this bitness
        let caminho: &[u16; 520] = if cfg!(target_pointer_width = "64") {
            &(*view).real64
        } else {
            &(*view).real32
        };
        let mut caminho_copia = [0u16; 520];
        caminho_copia.copy_from_slice(caminho);
        fechar_mapa(view, h);
        if caminho_copia[0] == 0 {
            return None;
        }
        // free the previous generation
        if !REAL_MOD.0.is_null() {
            let _ = windows::Win32::Foundation::FreeLibrary(REAL_MOD);
            REAL_MOD = HMODULE::default();
            REAL_PROC = None;
        }
        let hmod = LoadLibraryW(PCWSTR(caminho_copia.as_ptr())).ok()?;
        let proc_name = b"GetMsgProc\0";
        let addr = GetProcAddress(hmod, windows::core::PCSTR(proc_name.as_ptr()));
        let addr = addr?;
        REAL_MOD = hmod;
        REAL_PROC = Some(std::mem::transmute(addr));
        GEN_ATUAL = gen;
        REAL_PROC
    }
}

#[no_mangle]
pub extern "system" fn GetMsgProc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(None, code, w, l) };
    }
    match real_proc() {
        Some(proc) => unsafe { proc(code, w, l) },
        None => unsafe { CallNextHookEx(None, code, w, l) },
    }
}

pub fn _mapa_nome() -> [u16; 32] {
    MAP_NAME_W
}
pub fn _inst() -> HINSTANCE {
    unsafe { HINST }
}
pub fn _unused(_b: &[u8]) -> usize {
    MAP_NAME_W.len()
}
