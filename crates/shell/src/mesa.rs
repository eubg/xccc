//! Desktop: one layered (true-alpha) window per desktop icon, floating over
//! the real Explorer wallpaper. Explorer's own desktop icons are hidden by
//! `esconder`, so what you see is ours — but the wallpaper, the shell
//! folders and the files are the real Windows ones.

use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, DeleteDC, DeleteObject, DrawTextW,
    GetDC, GetStockObject, ReleaseDC, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER,
    DIB_RGB_COLORS, HBRUSH, HFONT, HPEN, NULL_BRUSH, PS_SOLID, RGBQUAD, TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DrawIconEx, GetCursorPos, GetWindowLongPtrW, GetWindowRect, PostMessageW,
    SetWindowLongPtrW, SetWindowPos, GWLP_USERDATA, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WINDOW_EX_STYLE, WINDOW_STYLE,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use larpmac_comum::win::{desenho, dwm};
use larpmac_comum::vidro::Retangulo;

use crate::{apps_lista, com, dir_bin, guardar_ajustes, invalidar, rect_cliente, Estado};

#[derive(Clone)]
pub struct IconeMesa {
    pub rotulo: String,
    pub alvo: String,       // path to open (or shell: namespace)
    pub icone: String,      // path for the icon lookup
    pub x: i32,             // DIP, screen coords
    pub y: i32,
    pub hwnd: HWND,
}

fn pasta_base(nome: &str) -> PathBuf {
    let user = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    PathBuf::from(user).join(nome)
}

fn specs() -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = Vec::new();
    // Desktop files & folders (real ones)
    let desk = pasta_base("Desktop");
    if let Ok(rd) = std::fs::read_dir(&desk) {
        let mut itens: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        itens.sort();
        for p in itens {
            let nome = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if nome.starts_with("desktop.ini") {
                continue;
            }
            v.push((nome, p.to_string_lossy().into_owned(), p.to_string_lossy().into_owned()));
        }
    }
    // Drives
    for letra in b'A'..=b'Z' {
        let p = format!("{}:\\", letra as char);
        if Path::new(&p).exists() {
            v.push((p.clone(), p.clone(), p.clone()));
        }
    }
    // Recycle Bin (namespace path works with ShellExecute and SHGetFileInfo)
    v.push(("Lixeira".into(), "shell:RecycleBinFolder".into(), "shell:RecycleBinFolder".into()));
    v
}

pub fn criar_icones() {
    let esp = com(|st| st.escala);
    let (sw, _sh) = tela_dip(esp);
    let lista = specs();
    let salvas: std::collections::HashMap<String, String> = com(|st| {
        st.ajustes.extra.iter().filter(|(k, _)| k.starts_with("mesa_pos_")).map(|(k, v)| (k.clone(), v.clone())).collect()
    });
    let mut criados: Vec<IconeMesa> = Vec::new();
    for (i, (rotulo, alvo, icone)) in lista.into_iter().enumerate() {
        let (x, y) = if let Some(s) = salvas.get(&format!("mesa_pos_{rotulo}")) {
            let mut it = s.split(',');
            let a: i32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let b: i32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            (a, b)
        } else {
            let col = (i / 8) as i32;
            let row = (i % 8) as i32;
            (sw - 104 - col * 98, 44 + row * 110)
        };
        criados.push(IconeMesa { rotulo, alvo, icone, x, y, hwnd: HWND::default() });
    }
    // create windows after dropping any borrow
    let mut prontos: Vec<IconeMesa> = Vec::new();
    for mut ic in criados {
        let h = criar_janela_icone(&ic, esp);
        ic.hwnd = h;
        prontos.push(ic);
    }
    com(|st| {
        st.mesa_icones = prontos;
        for (idx, ic) in st.mesa_icones.iter().enumerate() {
            if !ic.hwnd.0.is_null() {
                unsafe {
                    SetWindowLongPtrW(ic.hwnd, GWLP_USERDATA, (idx + 1) as isize);
                }
            }
        }
    });
    repintar_todos();
}

fn tela_dip(esp: f32) -> (i32, i32) {
    let w = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) };
    let h = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN) };
    (((w as f32) / esp) as i32, ((h as f32) / esp) as i32)
}

fn criar_janela_icone(ic: &IconeMesa, esp: f32) -> HWND {
    crate::criar_classe("LarpMacIconeMesa", Some(proc_icone));
    let classe: Vec<u16> = "LarpMacIconeMesa".encode_utf16().chain([0]).collect();
    let titulo: Vec<u16> = ic.rotulo.encode_utf16().chain([0]).collect();
    let w = (88.0 * esp) as i32;
    let h = (100.0 * esp) as i32;
    let x = (ic.x as f32 * esp) as i32;
    let y = (ic.y as f32 * esp) as i32;
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
            PCWSTR(classe.as_ptr()),
            PCWSTR(titulo.as_ptr()),
            WINDOW_STYLE(WS_POPUP.0),
            x,
            y,
            w,
            h,
            None,
            None,
            unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default() },
            None,
        )
    };
    match hwnd {
        Ok(hh) => {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hh, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE);
            }
            hh
        }
        Err(_) => HWND::default(),
    }
}

pub fn repintar_todos() {
    let hs: Vec<HWND> = com(|st| st.mesa_icones.iter().map(|i| i.hwnd).collect());
    for h in hs {
        invalidar(h);
    }
}

fn indice(hwnd: HWND) -> Option<usize> {
    let v = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if v <= 0 {
        None
    } else {
        Some((v - 1) as usize)
    }
}

unsafe extern "system" fn proc_icone(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            if let Some(idx) = indice(hwnd) {
                pintar(hwnd, idx);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONDOWN => {
            if let Some(idx) = indice(hwnd) {
                let esp = com(|st| st.escala);
                com(|st| st.mesa_selecionado = Some(idx));
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                com(|st| st.mesa_arrastando = Some((idx, pt.x - wr.left, pt.y - wr.top)));
                let _ = esp;
                let _ = SetCapture(hwnd);
                repintar_todos();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let arr = com(|st| st.mesa_arrastando);
            if let Some((idx, ox, oy)) = arr {
                if indice(hwnd) == Some(idx) {
                    let esp = com(|st| st.escala);
                    let mut pt = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut pt) };
                    let nx = pt.x - ox;
                    let ny = pt.y - oy;
                    unsafe {
                        let _ = SetWindowPos(hwnd, HWND::default(), nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    com(|st| {
                        if let Some(ic) = st.mesa_icones.get_mut(idx) {
                            ic.x = (nx as f32 / esp) as i32;
                            ic.y = (ny as f32 / esp) as i32;
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let arr = com(|st| {
                let a = st.mesa_arrastando.take();
                if let Some((idx, _, _)) = a {
                    if let Some(ic) = st.mesa_icones.get(idx) {
                        let chave = format!("mesa_pos_{}", ic.rotulo);
                        let v = format!("{},{}", ic.x, ic.y);
                        st.ajustes.extra.insert(chave, v);
                        guardar_ajustes(st);
                    }
                }
                a
            });
            let _ = arr;
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(idx) = indice(hwnd) {
                let alvo = com(|st| st.mesa_icones.get(idx).map(|i| i.alvo.clone()));
                if let Some(a) = alvo {
                    abrir_alvo(&a);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            if let Some(idx) = indice(hwnd) {
                menu_icone(hwnd, idx);
            }
            LRESULT(0)
        }
        WM_DESTROY => DefWindowProcW(hwnd, msg, w, l),
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn SWP_NOACTIVATE_FALSO() -> windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS {
    windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
}

pub fn abrir_alvo(alvo: &str) {
    let p = Path::new(alvo);
    if p.is_dir() {
        let finder = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
        if finder.exists() {
            lancar_com_args(&finder, alvo);
            return;
        }
    }
    let _ = apps_lista::lancar_caminho(p);
}

pub fn lancar_com_args(exe: &Path, args: &str) -> bool {
    let e: Vec<u16> = exe.to_string_lossy().encode_utf16().chain([0]).collect();
    let a: Vec<u16> = args.encode_utf16().chain([0]).collect();
    let r = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            PCWSTR::from_raw("open\0".encode_utf16().collect::<Vec<u16>>().as_ptr()),
            PCWSTR(e.as_ptr()),
            PCWSTR(a.as_ptr()),
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOW,
        )
    };
    (r.0 as isize) > 32
}

fn mover_para_lixeira(caminho: &str) -> bool {
    use windows::Win32::UI::Shell::{SHFileOperationW, SHFILEOPSTRUCTW};
    let de: Vec<u16> = caminho.encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW::default();
    op.wFunc = 3; // FO_DELETE
    op.pFrom = PCWSTR(de.as_ptr());
    op.fFlags = (0x40 | 0x4 | 0x400) as u16; // ALLOWUNDO|SILENT|NOERRORUI
    unsafe { SHFileOperationW(&mut op) == 0 }
}

fn menu_icone(hwnd: HWND, idx: usize) {
    let (rotulo, alvo) = com(|st| {
        st.mesa_icones.get(idx).map(|i| (i.rotulo.clone(), i.alvo.clone())).unwrap_or_default()
    });
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    let cmd = menu_popup(hwnd, pt.x, pt.y, &[(1, "Abrir"), (2, "Abrir com o Finder do LarpMac"), (3, "Propriedades"), (0, ""), (4, "Mover para a Lixeira")]);
    match cmd {
        Some(1) => abrir_alvo(&alvo),
        Some(2) => {
            let finder = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
            lancar_com_args(&finder, &alvo);
        }
        Some(3) => {
            let a: Vec<u16> = alvo.encode_utf16().chain([0]).collect();
            let verbo: Vec<u16> = "properties".encode_utf16().chain([0]).collect();
            unsafe {
                let _ = windows::Win32::UI::Shell::ShellExecuteW(None, PCWSTR(verbo.as_ptr()), PCWSTR(a.as_ptr()), PCWSTR::null(), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
            }
        }
        Some(4) => {
            if mover_para_lixeira(&alvo) {
                crate::notificar("Finder", &rotulo, "Movido para a Lixeira");
                // rebuild desktop icons (the file is gone)
                let antiga: Vec<HWND> = com(|st| st.mesa_icones.iter().map(|i| i.hwnd).collect());
                com(|st| st.mesa_icones.clear());
                for h in antiga {
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(h);
                    }
                }
                criar_icones();
            }
        }
        _ => {}
    }
}

/// Shared popup-menu helper (used by barra/dock too): [itens] (id,text),
/// id 0 = separator. Returns the chosen id.
pub fn menu_popup(hwnd: HWND, x: i32, y: i32, itens: &[(u32, &str)]) -> Option<u32> {
    unsafe {
        let menu = windows::Win32::UI::WindowsAndMessaging::CreatePopupMenu().ok()?;
        for (id, txt) in itens {
            if *id == 0 {
                let _ = windows::Win32::UI::WindowsAndMessaging::AppendMenuW(menu, windows::Win32::UI::WindowsAndMessaging::MF_SEPARATOR, 0, PCWSTR::null());
            } else {
                let wide: Vec<u16> = txt.encode_utf16().chain([0]).collect();
                let _ = windows::Win32::UI::WindowsAndMessaging::AppendMenuW(menu, windows::Win32::UI::WindowsAndMessaging::MF_STRING, *id as usize, PCWSTR(wide.as_ptr()));
                std::mem::forget(wide);
            }
        }
        let flags = windows::Win32::UI::WindowsAndMessaging::TPM_RETURNCMD | windows::Win32::UI::WindowsAndMessaging::TPM_LEFTBUTTON;
        let r = windows::Win32::UI::WindowsAndMessaging::TrackPopupMenuEx(menu, flags.0, x, y, hwnd, None);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyMenu(menu);
        if r.as_bool() {
            let v = r.0 as u32;
            if v == 0 { None } else { Some(v) }
        } else {
            None
        }
    }
}

fn pintar(hwnd: HWND, idx: usize) {
    let (rotulo, icone_caminho, selecionado, esp) = com(|st| {
        let ic = st.mesa_icones.get(idx);
        (
            ic.map(|i| i.rotulo.clone()).unwrap_or_default(),
            ic.map(|i| i.icone.clone()).unwrap_or_default(),
            st.mesa_selecionado == Some(idx),
            st.escala,
        )
    });
    let (w, h) = rect_cliente(hwnd);
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let tela = GetDC(HWND::default());
        let mem = CreateCompatibleDC(tela);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default()],
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        let Ok(bmp) = bmp else {
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(HWND::default(), tela);
            return;
        };
        let antigo = SelectObject(mem, bmp);
        if !bits.is_null() {
            std::ptr::write_bytes(bits as *mut u8, 0, (w * h * 4) as usize);
        }
        if selecionado {
            let pen: HPEN = CreatePen(PS_SOLID, ((1.5 * esp) as i32).max(1), windows::Win32::Foundation::COLORREF(0x00FF840A));
            let velho_pen = SelectObject(mem, pen);
            let brush = HBRUSH(GetStockObject(NULL_BRUSH).0);
            let velho_brush = SelectObject(mem, brush);
            let m = (4.0 * esp) as i32;
            let _ = windows::Win32::Graphics::Gdi::RoundRect(mem, m, m, w - m, h - m, (10.0 * esp) as i32, (10.0 * esp) as i32);
            SelectObject(mem, velho_brush);
            SelectObject(mem, velho_pen);
            let _ = DeleteObject(pen);
        }
        // icon
        let tam = (40.0 * esp) as i32;
        let ix = (w - tam) / 2;
        let iy = (6.0 * esp) as i32;
        if let Some(hicon) = larpmac_comum::win::icone::icone_do_arquivo(&icone_caminho, true) {
            let _ = DrawIconEx(mem, ix, iy, hicon, tam, tam, 0, None, windows::Win32::UI::WindowsAndMessaging::DI_NORMAL);
            larpmac_comum::win::icone::destruir_icone(hicon);
        }
        // label (shadow + white, like the classic desktop)
        let fonte: HFONT = CreateFontW(
            -((12.0 * esp) as i32),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            PCWSTR("Segoe UI\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
        );
        let velho_fonte = SelectObject(mem, fonte);
        let _ = SetBkMode(mem, TRANSPARENT);
        let mut wide: Vec<u16> = rotulo.encode_utf16().collect();
        let mut ret = RECT { left: (3.0 * esp) as i32, top: h - (36.0 * esp) as i32, right: w - (3.0 * esp) as i32, bottom: h - (2.0 * esp) as i32 };
        let flags = windows::Win32::Graphics::Gdi::DT_CENTER
            | windows::Win32::Graphics::Gdi::DT_WORDBREAK
            | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS;
        let _ = SetTextColor(mem, windows::Win32::Foundation::COLORREF(0x00000000));
        let mut ret2 = ret;
        ret2.left += 1;
        ret2.top += 1;
        let _ = DrawTextW(mem, &mut wide, &mut ret2 as *mut _, flags);
        let _ = SetTextColor(mem, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
        let _ = DrawTextW(mem, &mut wide, &mut ret as *mut _, flags);
        SelectObject(mem, velho_fonte);
        let _ = DeleteObject(fonte);

        // present as layered window
        let mut wr = RECT::default();
        let _ = GetWindowRect(hwnd, &mut wr);
        let dst = POINT { x: wr.left, y: wr.top };
        let size = SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let blend = windows::Win32::Graphics::Gdi::BLENDFUNCTION {
            BlendOp: windows::Win32::Graphics::Gdi::AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: windows::Win32::Graphics::Gdi::AC_SRC_ALPHA as u8,
        };
        let _ = windows::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            windows::Win32::Graphics::Gdi::HDC::default(),
            Some(&dst as *const POINT),
            Some(&size as *const SIZE),
            mem,
            Some(&src as *const POINT),
            windows::Win32::Foundation::COLORREF(0),
            Some(&blend as *const windows::Win32::Graphics::Gdi::BLENDFUNCTION),
            windows::Win32::UI::WindowsAndMessaging::ULW_ALPHA,
        );
        SelectObject(mem, antigo);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(HWND::default(), tela);
    }
    let _ = desenho::cor((0.0, 0.0, 0.0, 0.0));
    let _ = dwm::titulo_classe(hwnd);
    let _ = Retangulo::novo(0.0, 0.0, 1.0, 1.0);
}

pub fn _estado(_: &Estado) {}
