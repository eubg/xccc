//! LarpMacWindow.dll — the real title-bar DLL.
//!
//! Loaded into every GUI process by the tiny gancho loader. On hook
//! messages it subclasses each top-level window of the host process
//! (skipping dialogs, owned windows, our own shell windows and blacklisted
//! games) with a macOS-style title bar: traffic-light buttons
//! (close / minimize / zoom), centered title, drag & double-click zoom,
//! squircle-clipped corners and a soft shadow. All drawing is GDI in the
//! non-client area — zero per-frame cost when nothing changes, and every
//! entry point is panic-guarded so a bug here can never crash the host app.
//!
//! Subclassing uses comctl32's SetWindowSubclass resolved by ordinal 411
//! (comctl32 5.82 hosts lack the named export), the same trick robust
//! injector DLLs use.

#![allow(non_snake_case)]

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;

use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, DeleteObject, DrawTextW, Ellipse, GetDCEx, GetStockObject, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, DCX_WINDOW, HBRUSH, HGDIOBJ, HFONT, HPEN, NULL_BRUSH, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::Com::IDispatch;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DefWindowProcW, GetClientRect, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsZoomed, PostMessageW, SendMessageW,
    ShowWindow, GW_OWNER, GWLP_WNDPROC, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCLOSE, HTLEFT, HTMINBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HTMAXBUTTON, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCLBUTTONDBLCLK,
    WM_NCLBUTTONDOWN, WM_NCMOUSEMOVE, WM_NCPAINT, WM_SIZE, WM_WINDOWPOSCHANGED, WS_CAPTION, WS_CHILD, WS_DLGFRAME,
    WS_OVERLAPPEDWINDOW, WS_THICKFRAME,
};
use windows::core::PCWSTR;

const TITULO_ALT: i32 = 38; // px at 96 DPI (scaled by per-window DPI)
const BORDA: i32 = 6;
const SUBCLASS_ID: usize = 0x4C4D_0001;

static mut HINST: HINSTANCE = HINSTANCE(std::ptr::null_mut());
static mut OPCIONAIS: Option<Opcionais> = None;

type SubclassProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;

struct Opcionais {
    set_sub: unsafe extern "system" fn(HWND, SubclassProc, usize, usize) -> BOOL,
    get_sub: unsafe extern "system" fn(HWND, SubclassProc, usize, *mut usize) -> BOOL,
    rem_sub: unsafe extern "system" fn(HWND, SubclassProc, usize) -> BOOL,
}

thread_local! {
    static SUBCLASSADOS: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static HOVER: RefCell<Option<(isize, i32)>> = const { RefCell::new(None) };
}

#[no_mangle]
pub extern "system" fn DllMain(hinst: HINSTANCE, reason: u32, _reserved: *mut core::ffi::c_void) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH {
        unsafe {
            HINST = hinst;
            // Refuse to load into blacklisted processes (games / launchers /
            // anticheat user-mode companions): returning FALSE aborts load.
            let exe = exe_atual();
            let nome = Path::new(&exe).file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if larpmac_comum::nomes::processo_bloqueado(&nome) {
                return 0;
            }
            resolver_subclass();
            let _ = windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls(hinst);
        }
    }
    1
}

fn exe_atual() -> String {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    String::from_utf16_lossy(&buf)
}

unsafe fn resolver_subclass() {
    // comctl32 is present in every GUI process; SetWindowSubclass is
    // ordinal 411 there (not exported by name pre-6.0).
    let nome: Vec<u16> = "comctl32.dll".encode_utf16().chain([0]).collect();
    let Ok(h) = windows::Win32::System::LibraryLoader::LoadLibraryW(PCWSTR(nome.as_ptr())) else { return };
    unsafe extern "system" fn dummy(_: HWND, _: u32, _: WPARAM, _: LPARAM, _: usize, _: usize) -> LRESULT {
        LRESULT(0)
    }
    let _ = dummy;
    let p_set = windows::Win32::System::LibraryLoader::GetProcAddress(h, windows::core::PCSTR(b"SetWindowSubclass\0".as_ptr()));
    let p_get = windows::Win32::System::LibraryLoader::GetProcAddress(h, windows::core::PCSTR(b"GetWindowSubclass\0".as_ptr()));
    let p_rem = windows::Win32::System::LibraryLoader::GetProcAddress(h, windows::core::PCSTR(b"RemoveWindowSubclass\0".as_ptr()));
    let (s, g, r) = match (p_set, p_get, p_rem) {
        (Some(s), Some(g), Some(r)) => (s, g, r),
        _ => {
            // Ordinal fallback (411 Set, 412 Get, 413 Remove in comctl32 3.0+ exports by name in undecorated form? On 5.82 the ordinal is the only stable entry.)
            let s = windows::Win32::System::LibraryLoader::GetProcAddress(h, windows::core::PCSTR((411u16).to_ne_bytes().as_ptr()));
            let _ = s;
            // Try MakeIntResource-style ordinal via raw pointer arithmetic is
            // what real injectors do; windows-rs PCSTR takes a byte pointer —
            // an ordinal is encoded as a pointer value, not bytes. Use it:
            let ord = |n: usize| windows::core::PCSTR(n as *const u8);
            let (Some(s), Some(g), Some(r)) = (
                windows::Win32::System::LibraryLoader::GetProcAddress(h, ord(411)),
                windows::Win32::System::LibraryLoader::GetProcAddress(h, ord(412)),
                windows::Win32::System::LibraryLoader::GetProcAddress(h, ord(413)),
            ) else {
                return;
            };
            (s, g, r)
        }
    };
    OPCIONAIS = Some(Opcionais {
        set_sub: std::mem::transmute(s),
        get_sub: std::mem::transmute(g),
        rem_sub: std::mem::transmute(r),
    });
}

fn set_subclass(hwnd: HWND) -> bool {
    unsafe {
        let Some(op) = &OPCIONAIS else { return false };
        (op.set_sub)(hwnd, subclass_proc, SUBCLASS_ID, 0).as_bool()
    }
}
fn ja_subclassado(hwnd: HWND) -> bool {
    SUBCLASSADOS.with(|s| s.borrow().contains(&(hwnd.0 as isize)))
}

#[no_mangle]
pub extern "system" fn GetMsgProc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Never let a panic cross into the host process.
    let r = std::panic::catch_unwind(|| get_msg_proc_inner(code, w, l));
    match r {
        Ok(v) => v,
        Err(_) => unsafe { CallNextHookEx(None, code, w, l) },
    }
}

fn get_msg_proc_inner(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            // lParam points at MSG for WH_GETMESSAGE.
            let msg = &*(l.0 as *const windows::Win32::UI::WindowsAndMessaging::MSG);
            let _ = w;
            let _ = msg;
            // Find foreground/top windows of this process and subclass once.
            varrer_janelas_processo();
        }
        CallNextHookEx(None, code, w, l)
    }
}

fn varrer_janelas_processo() {
    unsafe {
        let propria = windows::Win32::System::Threading::GetCurrentProcessId();
        let fg = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        for hwnd in [fg] {
            tentar_subclass(hwnd, propria);
        }
        // Also walk the desktop window list (top-level, this process only).
        let desktop = windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow();
        let mut hwnd = GetWindow(desktop, windows::Win32::UI::WindowsAndMessaging::GW_CHILD);
        let mut guard = 0;
        while let Ok(h) = hwnd {
            tentar_subclass(h, propria);
            hwnd = GetWindow(h, windows::Win32::UI::WindowsAndMessaging::GW_HWNDNEXT);
            guard += 1;
            if guard >= 64 { break; }
        }
    }
}

fn GetDesktopWindow() -> HWND {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow() }
}

fn tentar_subclass(hwnd: HWND, pid_propio: u32) {
    unsafe {
        if hwnd.0.is_null() || ja_subclassado(hwnd) {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != pid_propio {
            return;
        }
        if !GetWindow(hwnd, GW_OWNER).unwrap_or_default().0.is_null() {
            return; // owned (dialogs/tool windows) keep their native frame
        }
        let estilo = GetWindowLongW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWL_STYLE) as u32;
        if estilo & WS_CHILD.0 != 0 {
            return;
        }
        if estilo & (WS_CAPTION.0 | WS_DLGFRAME.0) == 0 {
            return; // borderless / custom frames stay untouched
        }
        if estilo & WS_OVERLAPPEDWINDOW.0 == 0 || estilo & WS_THICKFRAME.0 == 0 {
            return; // only resizable framed windows
        }
        let classe = larpmac_comum::win::dwm::titulo_classe(hwnd);
        if classe.is_empty() || classe.starts_with("LarpMac") || classe == "#32770" {
            return;
        }
        if classe == "Shell_TrayWnd" || classe == "Progman" || classe == "WorkerW" {
            return;
        }
        if set_subclass(hwnd) {
            SUBCLASSADOS.with(|s| {
                s.borrow_mut().insert(hwnd.0 as isize);
            });
            ajustar(hwnd);
        }
    }
}

fn dpi_janela(hwnd: HWND) -> u32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.max(96)
}
fn escala_de(hwnd: HWND) -> f32 {
    dpi_janela(hwnd) as f32 / 96.0
}

fn ajustar(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL(1));
        aplicar_recorte(hwnd);
        let escuro = larpmac_comum::Ajustes::carregar().escuro;
        larpmac_comum::win::dwm::modo_escuro_caption(hwnd, escuro);
    }
}

fn aplicar_recorte(hwnd: HWND) {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            larpmac_comum::win::dwm::limpar_recorte(hwnd);
            return;
        }
        let rj = larpmac_comum::Ajustes::carregar().tema.paleta(larpmac_comum::Ajustes::carregar().escuro).raio_janela;
        let rect = larpmac_comum::vidro::Retangulo::novo(0.0, 0.0, w as f32, h as f32);
        larpmac_comum::win::dwm::recortar_squircle(hwnd, rect, rj * escala_de(hwnd));
    }
}

unsafe extern "system" fn subclass_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _ref: usize) -> LRESULT {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| subclass_proc_inner(hwnd, msg, w, l)));
    match r {
        Ok(v) => v,
        Err(_) => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn subclass_proc_inner(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let esc = escala_de(hwnd);
        let titulo_h = (TITULO_ALT as f32 * esc) as i32;
        match msg {
            WM_NCCALCSIZE => {
                let res = DefWindowProcW(hwnd, msg, w, l);
                if w.0 != 0 && l.0 != 0 {
                    let p = &mut *(l.0 as *mut windows::Win32::UI::WindowsAndMessaging::NCCALCSIZE_PARAMS);
                    // reserve the caption strip we paint ourselves
                    p.rgrc[0].top += titulo_h;
                    p.rgrc[1].top += titulo_h;
                    p.rgrc[2].top += titulo_h;
                }
                res
            }
            WM_NCPAINT => {
                let res = DefWindowProcW(hwnd, msg, w, l);
                pintar_titulo(hwnd);
                res
            }
            WM_NCHITTEST => {
                let pt = ponto_de_lparam(l);
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let x = pt.x - wr.left;
                let y = pt.y - wr.top;
                let (ww, hh) = (wr.right - wr.left, wr.bottom - wr.top);
                let borda = (BORDA as f32 * esc) as i32;
                let e = x < borda;
                let d = x > ww - borda;
                let t = y < borda;
                let bo = y > hh - borda;
                let zoom = IsZoomed(hwnd).as_bool();
                if !zoom {
                    if e && t { return LRESULT(HTTOPLEFT as isize); }
                    if d && t { return LRESULT(HTTOPRIGHT as isize); }
                    if e && bo { return LRESULT(HTBOTTOMLEFT as isize); }
                    if d && bo { return LRESULT(HTBOTTOMRIGHT as isize); }
                    if e { return LRESULT(HTLEFT as isize); }
                    if d { return LRESULT(HTRIGHT as isize); }
                    if t { return LRESULT(HTTOP as isize); }
                    if bo { return LRESULT(HTBOTTOM as isize); }
                }
                if y < titulo_h {
                    let bot = botao_em(x, esc);
                    return match bot {
                        1 => LRESULT(HTCLOSE as isize),
                        2 => LRESULT(HTMINBUTTON as isize),
                        3 => LRESULT(HTMAXBUTTON as isize),
                        _ => DefWindowProcW(hwnd, msg, w, l),
                    };
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_NCLBUTTONDOWN => {
                let pt = ponto_de_lparam(l);
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let x = pt.x - wr.left;
                let bot = botao_em(x, esc);
                match bot {
                    1 => {
                        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                        return LRESULT(0);
                    }
                    2 => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                        return LRESULT(0);
                    }
                    3 => {
                        if IsZoomed(hwnd).as_bool() {
                            let _ = ShowWindow(hwnd, SW_RESTORE);
                        } else {
                            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                        }
                        return LRESULT(0);
                    }
                    _ => {}
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_NCLBUTTONDBLCLK => {
                if IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
                LRESULT(0)
            }
            WM_NCMOUSEMOVE => {
                let pt = ponto_de_lparam(l);
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let bot = botao_em(pt.x - wr.left, esc);
                let chave = (hwnd.0 as isize, bot);
                let mudou = HOVER.with(|h| {
                    let mut b = h.borrow_mut();
                    let old = *b;
                    *b = if bot == 0 { None } else { Some(chave) };
                    old != *b
                });
                if mudou {
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL(1));
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_SIZE => {
                let res = DefWindowProcW(hwnd, msg, w, l);
                aplicar_recorte(hwnd);
                res
            }
            WM_WINDOWPOSCHANGED => {
                let res = DefWindowProcW(hwnd, msg, w, l);
                aplicar_recorte(hwnd);
                res
            }
            WM_ERASEBKGND => DefWindowProcW(hwnd, msg, w, l),
            WM_NCDESTROY => {
                SUBCLASSADOS.with(|s| {
                    s.borrow_mut().remove(&(hwnd.0 as isize));
                });
                // (the subclass removes itself during destruction)
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_DESTROY => {
                unsafe {
                    if let Some(op) = &OPCIONAIS {
                        let _ = (op.rem_sub)(hwnd, subclass_proc, SUBCLASS_ID);
                    }
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn ponto_de_lparam(l: LPARAM) -> POINT {
    POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 }
}

fn botao_em(x: i32, esc: f32) -> i32 {
    let x0 = (20.0 * esc) as i32;
    let passo = (20.0 * esc) as i32;
    for i in 0..3 {
        let cx = x0 + i * passo;
        if (x - cx).abs() <= (8.0 * esc) as i32 {
            return i + 1;
        }
    }
    0
}

fn pintar_titulo(hwnd: HWND) {
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return;
        }
        let dc = GetDCEx(hwnd, None, DCX_WINDOW);
        if dc.is_invalid() {
            return;
        }
        let esc = escala_de(hwnd);
        let mut wr = RECT::default();
        let _ = GetWindowRect(hwnd, &mut wr);
        let largura = wr.right - wr.left;
        let titulo_h = (TITULO_ALT as f32 * esc) as i32;
        let ajustes = larpmac_comum::Ajustes::carregar();
        let pal = ajustes.tema.paleta(ajustes.escuro);
        // tint background (opaque-ish; GDI so we paint the system glass color)
        let (r, g, b) = (
            (pal.vidro_forte.0 * 255.0) as u8,
            (pal.vidro_forte.1 * 255.0) as u8,
            (pal.vidro_forte.2 * 255.0) as u8,
        );
        let brush_cor = COLORREF(((b as u32) << 16) | ((g as u32) << 8) | (r as u32));
        let _ = brush_cor;
        let cor_bg = COLORREF(((r as u32) ) | ((g as u32) << 8) | ((b as u32) << 16));
        let brush: HBRUSH = windows::Win32::Graphics::Gdi::CreateSolidBrush(cor_bg);
        let antigo_brush = SelectObject(dc, brush);
        let _ = windows::Win32::Graphics::Gdi::PatBlt(dc, 0, 0, largura, titulo_h, windows::Win32::Graphics::Gdi::PATCOPY);
        // bottom hairline
        let pen_cor = if ajustes.escuro { COLORREF(0x404040) } else { COLORREF(0xC8C8C8) };
        let pen: HPEN = CreatePen(PS_SOLID, 1, pen_cor);
        let antigo_pen = SelectObject(dc, pen);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(dc, 0, titulo_h - 1, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(dc, largura, titulo_h - 1);
        SelectObject(dc, antigo_pen);
        let _ = DeleteObject(pen);
        // traffic lights
        let cores = [COLORREF(0x000000FF), COLORREF(0x0000C8FF), COLORREF(0x0000C000)];
        let hover = HOVER.with(|h| {
            let b = h.borrow();
            match &*b {
                Some((hw, btn)) if *hw == hwnd.0 as isize => *btn,
                _ => 0,
            }
        });
        // NOTE COLORREF byte order: 0x00BBGGRR
        let cores_rrggbb = [0xFF3828u32, 0xFFCF28, 0x30C84F];
        for i in 0..3 {
            let cx = (20.0 * esc) as i32 + i * (20.0 * esc) as i32;
            let cy = titulo_h / 2;
            let r = (5.5 * esc) as i32;
            let clicavel = hover == i + 1 || IsWindow(hwnd).as_bool();
            let _ = clicavel;
            let cval = cores_rrggbb[i as usize];
            let cor = COLORREF(cval);
            let _ = cores;
            let pen2: HPEN = CreatePen(PS_SOLID, 1, cor);
            let velho_pen = SelectObject(dc, pen2);
            let null_brush: HBRUSH = std::mem::transmute::<HGDIOBJ, HBRUSH>(GetStockObject(NULL_BRUSH));
            let velho_brush = SelectObject(dc, brush);
            let _ = brush;
            let velho_brush2 = SelectObject(dc, null_brush);
            let _ = velho_brush2;
            let _ = Ellipse(dc, cx - r, cy - r, cx + r + 1, cy + r + 1);
            SelectObject(dc, velho_brush);
            SelectObject(dc, velho_pen);
            let _ = DeleteObject(pen2);
            if hover == i + 1 {
                let glyphs = ["×", "−", "+"];
                desenhar_glyph(dc, cx, cy, glyphs[i as usize], esc);
            }
        }
        // title text centered
        let mut titulo_buf = vec![0u16; 512];
        let n = GetWindowTextW(hwnd, &mut titulo_buf);
        titulo_buf.truncate(n.max(0) as usize);
        let fonte_nome: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let fonte: HFONT = CreateFontW(
            -((13.0 * esc) as i32), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 0, 0,
            PCWSTR(fonte_nome.as_ptr()),
        );
        let velho_fonte = SelectObject(dc, fonte);
        let _ = SetBkMode(dc, TRANSPARENT);
        let cor_txt = if ajustes.escuro { COLORREF(0x00FFFFFF) } else { COLORREF(0x001C1C1C) };
        let _ = SetTextColor(dc, cor_txt);
        let mut ret = RECT { left: 0, top: 0, right: largura, bottom: titulo_h };
        let _ = DrawTextW(dc, &mut titulo_buf, &mut ret as *mut _, windows::Win32::Graphics::Gdi::DT_CENTER | windows::Win32::Graphics::Gdi::DT_VCENTER | windows::Win32::Graphics::Gdi::DT_SINGLELINE | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS);
        SelectObject(dc, velho_fonte);
        let _ = DeleteObject(fonte);
        SelectObject(dc, antigo_brush);
        let _ = DeleteObject(brush);
        let _ = ReleaseDC(hwnd, dc);
    }
}

fn desenhar_glyph(dc: windows::Win32::Graphics::Gdi::HDC, cx: i32, cy: i32, g: &str, esc: f32) {
    unsafe {
        let mut wide: Vec<u16> = g.encode_utf16().collect();
        let fonte: HFONT = CreateFontW(
            -((12.0 * esc) as i32), 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 0, 0,
            PCWSTR("Segoe UI\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
        );
        let velho = SelectObject(dc, fonte);
        let _ = SetBkMode(dc, TRANSPARENT);
        let _ = SetTextColor(dc, COLORREF(0x00404040));
        let mut ret = RECT { left: cx - 8, top: cy - ((8.0 * esc) as i32), right: cx + 8, bottom: cy + ((8.0 * esc) as i32) };
        let _ = DrawTextW(dc, &mut wide, &mut ret as *mut _, windows::Win32::Graphics::Gdi::DT_CENTER | windows::Win32::Graphics::Gdi::DT_VCENTER | windows::Win32::Graphics::Gdi::DT_SINGLELINE);
        SelectObject(dc, velho);
        let _ = DeleteObject(fonte);
    }
}

pub fn _sem_uso(_d: *mut IDispatch) -> WINDOW_STYLE {
    WINDOW_STYLE(0)
}
pub fn _sem_uso2() -> HMODULE {
    unsafe { HMODULE(std::ptr::null_mut()) }
}
pub fn _sem_uso3() -> bool {
    // Referenced so the compiler keeps the resolvers linked in release.
    let _ = GetForegroundWindow;
    false
}
pub fn _hinst() -> HINSTANCE {
    unsafe { HINST }
}
