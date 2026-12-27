//! The Dock: magnification, running indicators, bounce on launch, stacks,
//! Trash with real emptying. Pinned apps persist in ajustes.txt.
//! Signature-based refresh: rebuilds only when the running/pinned set
//! changes (foreground watcher calls this every tick).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, IsWindow, KillTimer, SetTimer, SetWindowPos,
    ShowWindow, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN,
    WM_TIMER, WINDOW_EX_STYLE, WINDOW_STYLE, WS_EX_TOPMOST, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
};

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::{self, Alinhar};

use crate::apps_lista;
use crate::{agora_ms, com, dir_bin, invalidar, mesa, mostrar_painel, obter_rt, Painel, Estado};

pub const DOCK_CLASS: &str = "LarpMacDock";

#[derive(Clone, Debug)]
pub struct DockItem {
    pub nome: String,
    pub caminho: PathBuf, // exe
    pub chave: String,    // stable id (lowercase file name)
    pub fixado: bool,
    pub rodando: bool,
    pub eh_lixeira: bool,
    pub eh_separador: bool,
    pub pasta: Option<PathBuf>,
}

const ALTURA_DOCK: f32 = 64.0; // DIP height of icon row area (incl. margin)

pub fn criar_dock() {
    let esp = com(|st| st.escala);
    crate::criar_classe(DOCK_CLASS, Some(proc_dock));
    let (sw, sh) = crate::barra::monitor_primario();
    let (w, h) = dimensoes(esp, 10);
    let classe: Vec<u16> = DOCK_CLASS.encode_utf16().chain([0]).collect();
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0),
            windows::core::PCWSTR(classe.as_ptr()),
            windows::core::PCWSTR("LarpMacDock\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            WINDOW_STYLE(WS_POPUP.0 | WS_VISIBLE.0),
            (sw - w) / 2,
            sh - h,
            w,
            h,
            None,
            None,
            unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null()).unwrap_or_default() },
            None,
        )
    };
    let hwnd = match hwnd {
        Ok(hh) => hh,
        Err(_) => HWND::default(),
    };
    com(|st| st.hwnd_dock = hwnd);
    larpmac_comum::win::dwm::aplicar_backdrop(hwnd, larpmac_comum::win::dwm::Backdrop::MicaAlt, com(|st| st.ajustes.escuro), false);
    let _ = esp;
    recompor(false);
}

fn dimensoes(esp: f32, n: usize) -> (i32, i32) {
    let tam = 48.0 * esp;
    let passo = tam + 6.0 * esp;
    let w = ((n as f32) * passo + 20.0 * esp) as i32;
    let h = ((ALTURA_DOCK + 10.0) * esp) as i32;
    (w.max(120), h)
}

fn chave_de(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn itens_padrão() -> Vec<DockItem> {
    let bin = dir_bin();
    let mut v: Vec<DockItem> = Vec::new();
    let mk = |nome: &str, exe: &str, v: &mut Vec<DockItem>| {
        v.push(DockItem { nome: nome.into(), caminho: bin.join(exe), chave: exe.to_ascii_lowercase(), fixado: true, rodando: false, eh_lixeira: false, eh_separador: false, pasta: None });
    };
    mk("Finder", larpmac_comum::nomes::FINDER_EXE, &mut v);
    mk("Safari", "LarpMacSafari.exe", &mut v);
    mk("Terminal", "LarpMacTerminal.exe", &mut v);
    mk("Calculadora", larpmac_comum::nomes::CALC_EXE, &mut v);
    mk("Notas", larpmac_comum::nomes::NOTES_EXE, &mut v);
    mk("Música", larpmac_comum::nomes::MUSIC_EXE, &mut v);
    mk("Fotos", larpmac_comum::nomes::PHOTOS_EXE, &mut v);
    mk("Ajustes", larpmac_comum::nomes::SETTINGS_EXE, &mut v);
    v
}

/// Rebuild the item list: pinned (saved order) then running-unpinned then
/// separator, Trash. Used at startup and whenever the running set changes.
pub fn recompor(forcar_icons: bool) {
    let itens = com(|st| {
        let salvos: Vec<String> = st.ajustes.dock_pinned.iter().map(|s| s.to_ascii_lowercase()).collect();
        let mut lista: Vec<DockItem> = Vec::new();
        if salvos.is_empty() {
            lista.extend(itens_padrão());
        } else {
            for chave in &salvos {
                if let Some(it) = itens_padrão().iter().find(|i| &i.chave == chave) {
                    lista.push(it.clone());
                } else if chave == "__lixeira__" {
                    // handled below
                } else {
                    // pinned app discovered from the bin dir
                    let bin = dir_bin();
                    let p = bin.join(chave);
                    if p.is_file() {
                        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        lista.push(DockItem { nome: apps_lista::nome_amigavel(&stem), caminho: p, chave: chave.clone(), fixado: true, rodando: false, eh_lixeira: false, eh_separador: false, pasta: None });
                    }
                }
            }
            // always include defaults that still exist but were not saved yet
            for d in itens_padrão() {
                if !lista.iter().any(|i| i.chave == d.chave) && d.caminho.is_file() {
                    lista.insert(0, d);
                }
            }
            lista.retain(|i| i.caminho.is_file());
        }
        // running, unpinned
        let rodando = apps_lista::processos_rodando();
        for (exe_low, nome) in &rodando {
            if lista.iter().any(|i| i.chave == *exe_low) {
                continue;
            }
            if exe_low.contains("larpmac") && !exe_low.contains("larpmacshell") {
                lista.push(DockItem { nome: nome.clone(), caminho: PathBuf::from(exe_low), chave: exe_low.clone(), fixado: false, rodando: true, eh_lixeira: false, eh_separador: false, pasta: None });
            }
        }
        for it in lista.iter_mut() {
            it.rodando = rodando.iter().any(|(e, _)| e == &it.chave);
        }
        lista.push(DockItem { nome: String::new(), caminho: PathBuf::new(), chave: "__sep__".into(), fixado: false, rodando: false, eh_lixeira: false, eh_separador: true, pasta: None });
        lista.push(DockItem { nome: "Lixeira".into(), caminho: PathBuf::new(), chave: "__lixeira__".into(), fixado: true, rodando: false, eh_lixeira: true, eh_separador: false, pasta: None });
        lista
    });
    let assinatura: String = itens.iter().map(|i| format!("{}:{};", i.chave, i.rodando as u8)).collect();
    let precisa = forcar_icons || com(|st| st.dock_assinatura != assinatura);
    if !precisa && !itens.is_empty() {
        return;
    }
    // icons
    let rt_dummy = com(|st| obter_rt(st, st.hwnd_dock));
    let mut fontes: Vec<ID2D1Bitmap> = Vec::new();
    if let Some(rt) = rt_dummy {
        for it in &itens {
            if it.eh_separador {
                continue;
            }
            let bmp = if it.eh_lixeira {
                larpmac_comum::win::icone::bitmap_do_arquivo(&rt, "shell:RecycleBinFolder", true)
            } else if it.caminho.is_file() {
                larpmac_comum::win::icone::bitmap_do_arquivo(&rt, &it.caminho.to_string_lossy(), true)
            } else {
                None
            };
            if let Some(b) = bmp {
                fontes.push(b);
            }
        }
    }
    com(|st| {
        st.dock_assinatura = assinatura.clone();
        st.dock_itens = itens;
        st.dock_escalas = vec![1.0; st.dock_itens.len()];
        st.dock_fonte = fontes;
        persistir_fixados(st);
    });
    reposicionar();
    let h = com(|st| st.hwnd_dock);
    invalidar(h);
}

fn persistir_fixados(st: &mut Estado) {
    let fix: Vec<String> = st.dock_itens.iter().filter(|i| i.fixado && !i.eh_lixeira && !i.eh_separador).map(|i| i.chave.clone()).collect();
    if !fix.is_empty() {
        st.ajustes.dock_pinned = fix;
        crate::guardar_ajustes(st);
    }
}

pub fn atualizar_se_assinatura_mudou() {
    // Cheap: recompute signature from running processes each second.
    let rodando = apps_lista::processos_rodando();
    let sig: String = rodando.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>().join(",");
    let atual = com(|st| st.dock_assinatura.clone());
    let _ = sig;
    let _ = &atual;
    recompor(false);
}

pub fn reposicionar() {
    let (hwnd, n, esp) = com(|st| (st.hwnd_dock, st.dock_itens.len(), st.escala));
    if hwnd.0.is_null() {
        return;
    }
    let (sw, sh) = crate::barra::monitor_primario();
    let magnificado = com(|st| st.ajustes.dock_magnificar);
    let _ = magnificado;
    let (w, h) = dimensoes(esp, n.max(1));
    unsafe {
        let _ = SetWindowPos(hwnd, HWND::default(), (sw - w) / 2, sh - h, w, h, SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER);
    }
}

fn layout(st: &Estado, w: f32, mouse_x: Option<f32>) -> Vec<(f32, f32, f32)> {
    // returns (cx, tamanho, icone_y_base) per item (physical px)
    let esp = st.escala;
    let tam0 = 48.0 * esp;
    let passo0 = tam0 + 6.0 * esp;
    let n = st.dock_itens.len();
    let total0 = (n as f32) * passo0;
    let mut larguras = vec![tam0; n];
    if let Some(mx) = mouse_x {
        let magnificar = st.ajustes.dock_magnificar;
        if magnificar {
            for (i, lw) in larguras.iter_mut().enumerate() {
                let cx0 = 10.0 * esp + (i as f32) * passo0 + tam0 / 2.0;
                let dist = (mx - cx0).abs();
                let raio = 110.0 * esp;
                let t = if dist < raio { 1.0 - dist / raio } else { 0.0 };
                let extra = (t * t) * 28.0 * esp;
                *lw += extra;
            }
        }
    }
    let total: f32 = larguras.iter().sum::<f32>() + ((n.saturating_sub(1)) as f32) * 6.0 * esp;
    let _ = total0;
    let mut x = (w - total) / 2.0;
    larguras.iter().map(|lw| {
        let cx = x + lw / 2.0;
        x += lw + 6.0 * esp;
        (cx, *lw, 0.0)
    }).collect()
}

fn desenhar(rt: &ID2D1RenderTarget, st: &mut Estado, hwnd: HWND) {
    let (w, h) = crate::rect_cliente(hwnd);
    let (w, h) = (w as f32, h as f32);
    let esp = st.escala;
    // glass body
    let corpo = Retangulo::novo(0.0, 0.0, w, h);
    desenho::desenhar_sombra(rt, corpo, 22.0 * esp);
    desenho::desenhar_vidro(rt, corpo, 22.0 * esp, &st.paleta(), st.ajustes.vidro_contorno, None, Some(&st.luz), st.ajustes.escuro);
    let mouse_x = st.dock_mouse.map(|(x, _)| x);
    let positions = layout(st, w, mouse_x);
    let agora = agora_ms();
    let pal = st.paleta();
    let mut fontes_iter = st.dock_fonte.iter();
    for (i, item) in st.dock_itens.clone().iter().enumerate() {
        let (cx, tam, _) = positions.get(i).copied().unwrap_or((0.0, 48.0 * esp, 0.0));
        if item.eh_separador {
            unsafe {
                if let Ok(br) = desenho::pincel_solido(rt, &desenho::cor_a((0.0, 0.0, 0.0, 1.0), if st.ajustes.escuro { 0.3 } else { 0.15 })) {
                    let y0 = h - 52.0 * esp;
                    let y1 = h - 14.0 * esp;
                    let _ = rt.DrawLine(D2D_POINT_2F { x: cx, y: y0 }, D2D_POINT_2F { x: cx, y: y1 }, &br, 1.0, None);
                }
            }
            continue;
        }
        let bmp = fontes_iter.next();
        let bounce = st.dock_bounce_ate.get(&i).map(|ate| agora < *ate).unwrap_or(false);
        let fase = if bounce {
            let rem = (st.dock_bounce_ate.get(&i).unwrap() - agora) as f32;
            let t = (rem / 600.0).min(1.0);
            ((1.0 - t) * std::f32::consts::TAU * 3.0).sin().abs() * 12.0 * esp * t
        } else { 0.0 };
        let base_y = h;
        let iy = base_y - 12.0 * esp - tam - fase;
        let ix = cx - tam / 2.0;
        if let Some(b) = bmp {
            unsafe {
                let _sz = b.GetSize();
                let dest = desenho::rect_d2d(Retangulo::novo(ix, iy, tam, tam));
                let _ = rt.DrawBitmap(b, Some(&dest), 1.0, desenho::interp_linear(), None);
            }
        } else {
            desenho::desenhar_circulo(rt, cx, iy + tam / 2.0, tam / 2.0, pal.acento);
        }
        // running indicator
        if item.rodando {
            desenho::desenhar_circulo(rt, cx, h - 5.0 * esp, 2.0 * esp, pal.texto);
        }
        if st.dock_hover == Some(i) {
            desenho::desenhar_texto_linha(rt, &item.nome, cx - 60.0 * esp, iy - 26.0 * esp, 120.0 * esp, 12.0 * esp, false, pal.texto, Alinhar::Centro);
        }
        st.dock_escalas[i] = tam / (48.0 * esp);
    }
}

unsafe extern "system" fn proc_dock(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            crate::com_pintura(hwnd, |rt, st| desenhar(rt, st, hwnd));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let esp = com(|st| st.escala);
            let (x, _y) = crate::mouse_pos(hwnd, l, esp);
            com(|st| st.dock_mouse = Some((x * esp, _y * esp)));
            // hover detection
            let (w2, _) = crate::rect_cliente(hwnd);
            let hit = com(|st| {
                let pos = layout(st, w2 as f32, Some(x * esp));
                st.dock_itens.iter().enumerate().find_map(|(i, it)| {
                    if it.eh_separador { return None; }
                    let (cx, tam, _) = pos.get(i).copied().unwrap_or((0.0, 0.0, 0.0));
                    if (x * esp - cx).abs() < tam / 2.0 && (_y * esp) > 6.0 { Some(i) } else { None }
                })
            });
            com(|st| st.dock_hover = hit);
            unsafe {
                let mut e = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT::default();
                e.cbSize = std::mem::size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32;
                e.dwFlags = windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE;
                e.hwndTrack = hwnd;
                let _ = TrackMouseEvent(&mut e);
            }
            invalidar(hwnd);
            LRESULT(0)
        }
        675 /* WM_MOUSELEAVE */ => {
            com(|st| {
                st.dock_mouse = None;
                st.dock_hover = None;
            });
            invalidar(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let esp = com(|st| st.escala);
            let (x, _y) = crate::mouse_pos(hwnd, l, esp);
            let (w2, _) = crate::rect_cliente(hwnd);
            let idx = com(|st| {
                let pos = layout(st, w2 as f32, st.dock_mouse.map(|(mx, _)| mx));
                st.dock_itens.iter().enumerate().find_map(|(i, it)| {
                    if it.eh_separador { return None; }
                    let (cx, tam, _) = pos.get(i).copied().unwrap_or((0.0, 0.0, 0.0));
                    if (x * esp - cx).abs() < tam / 2.0 { Some(i) } else { None }
                })
            });
            if let Some(i) = idx {
                clicar(hwnd, i);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let esp = com(|st| st.escala);
            let (x, _y) = crate::mouse_pos(hwnd, l, esp);
            let (w2, _) = crate::rect_cliente(hwnd);
            let idx = com(|st| {
                let pos = layout(st, w2 as f32, st.dock_mouse.map(|(mx, _)| mx));
                st.dock_itens.iter().enumerate().find_map(|(i, it)| {
                    if it.eh_separador { return None; }
                    let (cx, tam, _) = pos.get(i).copied().unwrap_or((0.0, 0.0, 0.0));
                    if (x * esp - cx).abs() < tam / 2.0 { Some(i) } else { None }
                })
            });
            if let Some(i) = idx {
                menu_item(hwnd, i);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if w.0 == 77 {
                invalidar(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

pub fn tick_animacao() {
    let h = com(|st| st.hwnd_dock);
    if !h.0.is_null() {
        let tem_bounce = com(|st| !st.dock_bounce_ate.is_empty());
        if tem_bounce {
            invalidar(h);
            let restam = com(|st| {
                let agora = agora_ms();
                st.dock_bounce_ate.retain(|_, ate| *ate > agora);
                st.dock_bounce_ate.len()
            });
            if restam == 0 {
                unsafe {
                    let _ = KillTimer(h, 77);
                }
            }
        }
    }
}

fn clicar(hwnd: HWND, i: usize) {
    let item = com(|st| st.dock_itens.get(i).cloned());
    let Some(item) = item else { return };
    if item.eh_lixeira {
        let exe = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
        mesa::lancar_com_args(&exe, "shell:RecycleBinFolder");
        return;
    }
    if item.rodando {
        focar_app(&item.chave);
        return;
    }
    // launch + bounce
    com(|st| st.dock_bounce_ate.insert(i, agora_ms() + 600));
    unsafe {
        let _ = SetTimer(hwnd, 77, 16, None);
    }
    let _ = apps_lista::lancar_caminho(&item.caminho);
}

fn focar_app(chave: &str) {
    for j in apps_lista::janelas_topo() {
        if j.exe.to_ascii_lowercase().ends_with(chave) || j.exe.to_ascii_lowercase().contains(chave) {
            apps_lista::focar_janela(j.hwnd);
            return;
        }
    }
}

fn menu_item(hwnd: HWND, i: usize) {
    let item = com(|st| st.dock_itens.get(i).cloned());
    let Some(item) = item else { return };
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    if item.eh_lixeira {
        let cmd = mesa::menu_popup(hwnd, pt.x, pt.y - 40, &[(1, "Abrir a Lixeira"), (0, ""), (2, "Esvaziar Lixeira…")]);
        if cmd == Some(2) {
            esvaziar_lixo_confirmar(hwnd);
        } else if cmd == Some(1) {
            clicar(hwnd, i);
        }
        return;
    }
    let fixar_txt: &str = if item.fixado { "Remover do Dock" } else { "Manter no Dock" };
    let cmd = mesa::menu_popup(hwnd, pt.x, pt.y - 40, &[(1, "Abrir"), (0, ""), (2, fixar_txt), (3, "Mostrar no Finder"), (0, ""), (4, "Forçar Saída")]);
    match cmd {
        Some(1) => clicar(hwnd, i),
        Some(2) => {
            com(|st| {
                if let Some(it) = st.dock_itens.get_mut(i) {
                    it.fixado = !it.fixado;
                    let chave_it = it.chave.clone();
                    if !it.fixado {
                        st.ajustes.dock_pinned.retain(|c| c.to_ascii_lowercase() != chave_it.to_ascii_lowercase());
                    } else if !st.ajustes.dock_pinned.iter().any(|c| c.eq_ignore_ascii_case(&chave_it)) {
                        st.ajustes.dock_pinned.push(chave_it);
                    }
                    let itens = st.dock_itens.clone();
                    st.dock_itens = itens;
                }
                persistir_fixados(st);
            });
            recompor(true);
        }
        Some(3) => {
            let pasta = item.caminho.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let exe = dir_bin().join(larpmac_comum::nomes::FINDER_EXE);
            mesa::lancar_com_args(&exe, &pasta);
        }
        Some(4) => {
            apps_lista::fechar_janelas_do_exe(&item.chave);
        }
        _ => {}
    }
}

fn esvaziar_lixo_confirmar(_hwnd: HWND) {
    // Real empty via SHEmptyRecycleBin, no confirmation dialog framework here:
    // confirm with a native MessageBox.
    let r = unsafe {
        windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            windows::core::PCWSTR("Esvaziar a Lixeira permanentemente?\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            windows::core::PCWSTR("Lixeira\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MB_YESNO | windows::Win32::UI::WindowsAndMessaging::MB_ICONWARNING,
        )
    };
    if r.0 == windows::Win32::UI::WindowsAndMessaging::IDYES.0 as i32 {
        unsafe {
            let _ = windows::Win32::UI::Shell::SHEmptyRecycleBinW(HWND::default(), windows::core::PCWSTR::null(), 0x1 | 0x2);
        }
        crate::notificar("Finder", "Lixeira", "A Lixeira foi esvaziada.");
    }
    let _ = mostrar_painel;
    let _ = Painel::Spotlight;
}

/// Process list (exe lower path, friendly name) — used by Dock & switcher.
pub fn _usado(_m: &HashMap<String, String>) {}
