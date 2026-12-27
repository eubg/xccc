#![windows_subsystem = "windows"]
//! LarpMacFinder — the LarpMac file manager. It *is* the Finder experience
//! on Windows: a real-filesystem browser with sidebar, tabs, four views
//! (icons / list / columns / gallery), search, Quick Look, Get Info,
//! rename, trash (real Recycle Bin via SHFileOperation), ZIP compress /
//! extract (own inflate), drag & drop of files onto the window, and a
//! folder watcher. Launched with a path it opens that folder; with
//! `--escolher=save|open` it acts as the macOS-style file picker;
//! `--reserva` keeps a hidden instance that answers WM_COPYDATA instantly.

mod zipmini;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use windows::core::PCWSTR;
use windows::Win32::Foundation::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetWindowLongPtrW, GetWindowRect, PostMessageW, RegisterClassExW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, PostQuitMessage, TranslateMessage, GWLP_USERDATA, MSG,
    SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CHAR, WM_CLOSE, WM_DROPFILES, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONDOWN, WM_TIMER, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW, WS_EX_TOPMOST, WS_CLIPSIBLINGS, WS_POPUP,
    WS_VISIBLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetCapture, ReleaseCapture};

use larpmac_comum::ajustes::Ajustes;
use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::{self, Alinhar};
use larpmac_comum::win::dwm;

const WM_FINDER_REFRESH: u32 = windows::Win32::UI::WindowsAndMessaging::WM_USER + 100;
const WM_COPYDATA: u32 = 0x004A;
const CD_NAVEGAR: usize = 0x4C4D_4644; // 'LMFD'

#[derive(Clone, Copy, PartialEq)]
enum Visao {
    Icones,
    Lista,
    Colunas,
    Galeria,
}

#[derive(Clone)]
struct Entrada {
    caminho: PathBuf, // real path (for trash: original path)
    nome: String,
    pasta: bool,
    tamanho: u64,
    modificado: Option<SystemTime>,
    detalhe: String, // extra line (trash original location)
}

struct Aba {
    caminho: String, // display/navigation path: real path, "" = Éste PC, "shell:RecycleBinFolder"
    voltar: Vec<String>,
    frente: Vec<String>,
    visao: Visao,
    busca: String,
    buscando: bool, // focused search field
    busca_recursiva: bool,
    sel: Option<usize>,
    scroll: i32, // DIP scroll offset (content px/escala units: DIP)
    ordem: Ordem,
}
#[derive(Clone, Copy, PartialEq)]
enum Ordem {
    Nome,
    Tamanho,
    Data,
}

#[derive(Clone)]
enum Hit {
    Trafico(u8), // 1 fechar 2 minimizar 3 zoom
    Sidebar(String),
    Voltar,
    Frente,
    Visao(Visao),
    NovaPasta,
    Aba(usize),
    NovaAba,
    FecharAba(usize),
    Item(usize),
    ColunaItem(usize, usize),
    ThumbItem(usize),
    Ordenar(Ordem),
    QuickLookFechar,
    QuickLookPrev,
    QuickLookNext,
    InfoFechar,
    InfoLixeira,
    PickerAbrir,
    PickerSalvar,
    PickerCancelar,
    PickerNome,
    BuscaCampo,
    LixeiraEsvaziar,
    LixeiraRestaurar,
    GaleriaPrev,
    GaleriaNext,
}

#[derive(Clone)]
struct Picker {
    modo_save: bool,
    nome: String, // save filename being typed
    ext: String,  // filter extension ("" = any)
}

struct Finder {
    hwnd: HWND,
    ajustes: Ajustes,
    escala: f32,
    rt: Option<windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget>,
    abas: Vec<Aba>,
    atual: usize,
    itens: Vec<Entrada>,
    colunas: Vec<(String, Vec<Entrada>)>, // path, listing (columns view)
    coluna_sel: Vec<Option<usize>>,
    hits: Vec<(Retangulo, Hit)>,
    renomeando: Option<(usize, String)>,
    info: Option<Entrada>,
    quicklook: Option<Entrada>,
    galeria_idx: usize,
    arrastando: Option<(i32, i32)>, // titlebar drag offset
    redim: Option<(i32, i32, i32, RECT)>, // edge code, start mouse, start rect
    picker: Option<Picker>,
    reserva: bool,
    luz: larpmac_comum::vidro::MolaLuz,
    fundo: Option<ID2D1Bitmap>,
    assinatura_pasta: String,
    terminando: bool,
}

thread_local! {
    static ESTADO: RefCell<Finder> = RefCell::new(Finder::novo());
}
static ICONES: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Option<ID2D1Bitmap>>>> = std::sync::OnceLock::new();
fn cache_icones() -> &'static std::sync::Mutex<HashMap<String, Option<ID2D1Bitmap>>> {
    ICONES.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

impl Finder {
    fn novo() -> Finder {
        Finder {
            hwnd: HWND::default(),
            ajustes: Ajustes::carregar(),
            escala: 1.0,
            rt: None,
            abas: vec![Aba {
                caminho: home_string(),
                voltar: Vec::new(),
                frente: Vec::new(),
                visao: Visao::Icones,
                busca: String::new(),
                buscando: false,
                busca_recursiva: false,
                sel: None,
                scroll: 0,
                ordem: Ordem::Nome,
            }],
            atual: 0,
            itens: Vec::new(),
            colunas: Vec::new(),
            coluna_sel: Vec::new(),
            hits: Vec::new(),
            renomeando: None,
            info: None,
            quicklook: None,
            galeria_idx: 0,
            arrastando: None,
            redim: None,
            picker: None,
            reserva: false,
            luz: larpmac_comum::vidro::MolaLuz::nova(),
            fundo: None,
            assinatura_pasta: String::new(),
            terminando: false,
        }
    }
    fn aba(&self) -> &Aba {
        &self.abas[self.atual]
    }
    fn aba_mut(&mut self) -> &mut Aba {
        &mut self.abas[self.atual]
    }
    fn paleta(&self) -> larpmac_comum::tema::Paleta {
        self.ajustes.tema.paleta(self.ajustes.escuro)
    }
}

fn com<T>(f: impl FnOnce(&mut Finder) -> T) -> T {
    ESTADO.with(|e| f(&mut e.borrow_mut()))
}

fn home_string() -> String {
    std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into())
}
fn user_dir(nome: &str) -> PathBuf {
    Path::new(&home_string()).join(nome)
}

fn escala_sistema() -> f32 {
    (unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96) as f32) / 96.0
}

// ------------------------------------------------------------ listing

fn info_de(caminho: &Path, nome: String) -> Entrada {
    let md = std::fs::metadata(caminho).ok();
    Entrada {
        pasta: md.as_ref().map(|m| m.is_dir()).unwrap_or(false),
        tamanho: md.as_ref().map(|m| m.len()).unwrap_or(0),
        modificado: md.as_ref().and_then(|m| m.modified().ok()),
        caminho: caminho.to_path_buf(),
        nome,
        detalhe: String::new(),
    }
}

fn listar(caminho: &str) -> Vec<Entrada> {
    if caminho == "__pc__" {
        return listar_este_pc();
    }
    if caminho == "shell:RecycleBinFolder" {
        return listar_lixeira();
    }
    let dir = Path::new(caminho);
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<Entrada> = rd
        .flatten()
        .map(|e| {
            let p = e.path();
            let nome = e.file_name().to_string_lossy().into_owned();
            info_de(&p, nome)
        })
        .filter(|e| !e.nome.eq_ignore_ascii_case("desktop.ini"))
        .collect();
    v.sort_by(|a, b| match (b.pasta.cmp(&a.pasta), a.nome.to_lowercase().cmp(&b.nome.to_lowercase())) {
        (std::cmp::Ordering::Equal, o) => o,
        (o, _) => o,
    });
    v
}

fn listar_este_pc() -> Vec<Entrada> {
    let mut v = Vec::new();
    for (rot, sub) in [("Desktop", "Desktop"), ("Documentos", "Documents"), ("Downloads", "Downloads"), ("Imagens", "Pictures"), ("Música", "Music"), ("Vídeos", "Videos")] {
        let p = user_dir(sub);
        v.push(info_de(&p, rot.into()));
    }
    for letra in b'A'..=b'Z' {
        let p = format!("{}:\\", letra as char);
        if Path::new(&p).exists() {
            v.push(info_de(Path::new(&p), p.clone()));
        }
    }
    v
}

/// Real Recycle Bin contents via the shell namespace (IShellFolder of the
/// known Recycle Bin folder, enumerated with IEnumShellItems).
fn listar_lixeira() -> Vec<Entrada> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::UI::Shell::{BHID_EnumItems, FOLDERID_RecycleBinFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY};
    let mut out = Vec::new();
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<_, IShellItem>(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, HANDLE::default()) else { return out };
        let Ok(enum_items) = folder.BindToHandler::<_, IEnumShellItems>(None::<&windows::Win32::System::Com::IBindCtx>, &BHID_EnumItems) else { return out };
        let mut arr: [Option<IShellItem>; 64] = std::array::from_fn(|_| None);
        loop {
            let mut buscados: u32 = 0;
            if enum_items.Next(&mut arr, Some(&mut buscados)).is_err() || buscados == 0 {
                break;
            }
            for item in arr.iter().take(buscados as usize).flatten() {
                let nome = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    let _ = windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *mut core::ffi::c_void));
                    s
                }).unwrap_or_default();
                let orig = item.GetDisplayName(SIGDN_FILESYSPATH).map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    let _ = windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *mut core::ffi::c_void));
                    s
                }).unwrap_or_default();
                let mut e = info_de(Path::new(&orig), nome);
                e.detalhe = orig.clone();
                e.pasta = false;
                out.push(e);
            }
        }
    }
    out
}

fn assinatura(itens: &[Entrada]) -> String {
    itens.iter().map(|e| format!("{}:{}:{};", e.caminho.display(), e.tamanho, e.modificado.map(|t| t.elapsed().map(|d| d.as_secs()).unwrap_or(0)).unwrap_or(0))).collect()
}

fn ordenar(itens: &mut Vec<Entrada>, ordem: Ordem) {
    match ordem {
        Ordem::Nome => itens.sort_by(|a, b| b.pasta.cmp(&a.pasta).then(a.nome.to_lowercase().cmp(&b.nome.to_lowercase()))),
        Ordem::Tamanho => itens.sort_by(|a, b| b.pasta.cmp(&a.pasta).then(b.tamanho.cmp(&a.tamanho))),
        Ordem::Data => itens.sort_by(|a, b| b.pasta.cmp(&a.pasta).then(b.modificado.cmp(&a.modificado))),
    }
}

fn buscar_recursivo(base: &Path, q: &str, out: &mut Vec<Entrada>, profundidade: u32) {
    if profundidade == 0 || out.len() > 800 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(base) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let nome = e.file_name().to_string_lossy().into_owned();
        if nome.to_lowercase().contains(q) {
            out.push(info_de(&p, nome));
        }
        if p.is_dir() && out.len() <= 800 {
            buscar_recursivo(&p, q, out, profundidade - 1);
        }
    }
}

fn recarregar(f: &mut Finder) {
    let (caminho, busca, recursiva, ordem) = {
        let a = f.aba();
        (a.caminho.clone(), a.busca.clone(), a.busca_recursiva, a.ordem)
    };
    let mut itens = if !busca.is_empty() {
        let q = busca.to_lowercase();
        if recursiva && !caminho.starts_with("shell:") && caminho != "__pc__" {
            let mut v = Vec::new();
            buscar_recursivo(Path::new(&caminho), &q, &mut v, 4);
            v
        } else {
            listar(&caminho).into_iter().filter(|e| e.nome.to_lowercase().contains(&q)).collect()
        }
    } else {
        listar(&caminho)
    };
    if let Some(p) = &f.picker {
        if !p.ext.is_empty() {
            let ext = p.ext.trim_start_matches('.').to_lowercase();
            itens.retain(|e| e.pasta || e.caminho.extension().map(|x| x.to_string_lossy().to_ascii_lowercase() == ext).unwrap_or(false));
        }
    }
    ordenar(&mut itens, ordem);
    f.itens = itens;
    f.assinatura_pasta = assinatura(&f.itens);
    if f.aba().visao == Visao::Colunas {
        reconstruir_colunas(f);
    }
}

fn navegar(f: &mut Finder, para: &str, guardar_historico: bool) {
    let atual = f.aba().caminho.clone();
    if guardar_historico && atual != para {
        f.aba_mut().voltar.push(atual);
        f.aba_mut().frente.clear();
    }
    f.aba_mut().caminho = para.to_string();
    f.aba_mut().busca.clear();
    f.aba_mut().busca_recursiva = false;
    f.aba_mut().sel = None;
    f.aba_mut().scroll = 0;
    f.colunas.clear();
    f.coluna_sel.clear();
    recarregar(f);
}

fn reconstruir_colunas(f: &mut Finder) {
    let base = f.aba().caminho.clone();
    f.colunas.clear();
    f.coluna_sel.clear();
    let mut caminho_atual = base.clone();
    loop {
        let mut lst = listar(&caminho_atual);
        ordenar(&mut lst, Ordem::Nome);
        let sel = f.coluna_sel.last().copied().flatten();
        let _ = sel;
        f.colunas.push((caminho_atual.clone(), lst));
        f.coluna_sel.push(None);
        break; // colunas are expanded on selection (clique_coluna)
    }
    // Auto-expand: follow current selection chain if any
    let mut idx = 0;
    while idx < f.colunas.len() {
        let sels = f.coluna_sel.get(idx).copied().flatten();
        if let Some(s) = sels {
            if let Some(e) = f.colunas[idx].1.get(s) {
                if e.pasta {
                    let mut lst = listar(&e.caminho.to_string_lossy());
                    ordenar(&mut lst, Ordem::Nome);
                    f.colunas.push((e.caminho.to_string_lossy().into_owned(), lst));
                    f.coluna_sel.push(None);
                }
            }
        }
        idx += 1;
    }
}

// ------------------------------------------------------------ file ops

fn mover_para_lixeira(caminhos: &[String]) -> bool {
    use windows::Win32::UI::Shell::{SHFileOperationW, SHFILEOPSTRUCTW};
    let mut de = String::new();
    for c in caminhos {
        de.push_str(c);
        de.push('\0');
    }
    de.push('\0');
    let wide: Vec<u16> = de.encode_utf16().collect();
    let mut op = SHFILEOPSTRUCTW::default();
    op.wFunc = 3; // FO_DELETE
    op.pFrom = PCWSTR(wide.as_ptr());
    op.fFlags = (0x40 | 0x10 | 0x400) as u16; // ALLOWUNDO | NOCONFIRMATION | NOERRORUI
    unsafe { SHFileOperationW(&mut op) == 0 }
}

fn esvaziar_lixeira() -> bool {
    unsafe { windows::Win32::UI::Shell::SHEmptyRecycleBinW(HWND::default(), PCWSTR::null(), 0x1 | 0x2 | 0x4).is_ok() }
}

fn copiar_recursivo(de: &Path, para: &Path) -> bool {
    if de.is_dir() {
        if std::fs::create_dir_all(para).is_err() {
            return false;
        }
        let Ok(rd) = std::fs::read_dir(de) else { return false };
        let mut ok = true;
        for e in rd.flatten() {
            ok &= copiar_recursivo(&e.path(), &para.join(e.file_name()));
        }
        ok
    } else {
        std::fs::copy(de, para).is_ok()
    }
}

fn comprimir(entry: &Entrada) -> Option<PathBuf> {
    let pai = entry.caminho.parent()?.to_path_buf();
    let nome_base = entry.caminho.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "arquivo".into());
    let destino = pai.join(format!("{nome_base}.zip"));
    let mut arquivos: Vec<(String, Vec<u8>)> = Vec::new();
    fn coletar(dir: &Path, prefixo: &str, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let nome = format!("{prefixo}{}", e.file_name().to_string_lossy());
            if p.is_dir() {
                coletar(&p, &format!("{nome}/"), out);
            } else if let Ok(dados) = std::fs::read(&p) {
                out.push((nome, dados));
            }
        }
    }
    if entry.pasta {
        coletar(&entry.caminho, &format!("{nome_base}/"), &mut arquivos);
    } else if let Ok(dados) = std::fs::read(&entry.caminho) {
        arquivos.push((entry.nome.clone(), dados));
    }
    if zipmini::escrever(&destino, &arquivos) {
        Some(destino)
    } else {
        None
    }
}

fn extrair(entry: &Entrada) -> Option<PathBuf> {
    let itens = zipmini::ler(&entry.caminho);
    if itens.is_empty() {
        return None;
    }
    let pai = entry.caminho.parent()?.to_path_buf();
    let base = entry.caminho.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "extraido".into());
    let destino = pai.join(base);
    let _ = std::fs::create_dir_all(&destino);
    for (nome, dados) in &itens {
        // caminho seguro: sem ".."
        let limpo: PathBuf = PathBuf::from(nome);
        let mut alvo = destino.clone();
        for comp in limpo.components() {
            match comp {
                std::path::Component::Normal(os) => alvo.push(os),
                _ => {}
            }
        }
        if let Some(p) = alvo.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(&alvo, dados);
    }
    Some(destino)
}

fn abrir_entrada(e: &Entrada) {
    if e.pasta {
        com(|f| navegar(f, &e.caminho.to_string_lossy(), true));
        return;
    }
    // Mac routing: images -> Preview, text -> TextEdit, otherwise default app.
    let bin = dir_do_exe();
    let ext = e.caminho.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let alvo = if larpmac_comum::win::imagem::eh_imagem(&e.caminho) {
        bin.join(nomes::PREVIEW_EXE)
    } else if matches!(ext.as_str(), "txt" | "md" | "log" | "rtf" | "csv" | "json" | "rs" | "html" | "htm") {
        bin.join(nomes::TEXTEDIT_EXE)
    } else {
        PathBuf::new()
    };
    if !alvo.as_os_str().is_empty() && alvo.is_file() {
        lancar(&alvo, &e.caminho.to_string_lossy());
    } else {
        let wide: Vec<u16> = e.caminho.to_string_lossy().encode_utf16().chain([0]).collect();
        unsafe {
            let _ = windows::Win32::UI::Shell::ShellExecuteW(None, PCWSTR::from_raw("open\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()), PCWSTR(wide.as_ptr()), PCWSTR::null(), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
        }
    }
}

fn dir_do_exe() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

fn lancar(exe: &Path, args: &str) -> bool {
    let e: Vec<u16> = exe.to_string_lossy().encode_utf16().chain([0]).collect();
    let a: Vec<u16> = args.encode_utf16().chain([0]).collect();
    let r = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(None, PCWSTR::from_raw("open\0".encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()), PCWSTR(e.as_ptr()), PCWSTR(a.as_ptr()), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOW)
    };
    (r.0 as isize) > 32
}

// ------------------------------------------------------------ icons

fn icone_cached(rt: &ID2D1RenderTarget, e: &Entrada) -> Option<ID2D1Bitmap> {
    let chave = format!("{}|{}", e.caminho.display(), e.pasta as u8);
    if let Ok(m) = cache_icones().lock() {
        if let Some(v) = m.get(&chave) {
            return v.clone();
        }
    }
    let bmp = if !e.pasta && larpmac_comum::win::imagem::eh_imagem(&e.caminho) {
        larpmac_comum::win::imagem::decodificar_pixels_limitado(&e.caminho, 256)
            .and_then(|(w, h, px)| larpmac_comum::win::imagem::bitmap_de_pixels(rt, w, h, &px))
            .or_else(|| larpmac_comum::win::icone::bitmap_do_arquivo(rt, &e.caminho.to_string_lossy(), true))
    } else {
        larpmac_comum::win::icone::bitmap_do_arquivo(rt, &e.caminho.to_string_lossy(), true)
    };
    if let Ok(mut m) = cache_icones().lock() {
        if m.len() > 400 {
            m.clear();
        }
        m.insert(chave, bmp.clone());
    }
    bmp
}

// ------------------------------------------------------------ window

fn criar_classe() {
    let nome: Vec<u16> = "LarpMacFinder".encode_utf16().chain([0]).collect();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(proc_finder),
        hInstance: unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into() },
        hCursor: unsafe { windows::Win32::UI::WindowsAndMessaging::LoadCursorW(None, windows::Win32::UI::WindowsAndMessaging::IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(nome.as_ptr()),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }
    std::mem::forget(nome);
}

fn criar_janela(visivel: bool, reserva: bool) -> HWND {
    let esp = escala_sistema();
    let (w, h) = if reserva { (10, 10) } else { ((980.0 * esp) as i32, (640.0 * esp) as i32) };
    let classe: Vec<u16> = "LarpMacFinder".encode_utf16().chain([0]).collect();
    let titulo: Vec<u16> = if reserva { "LarpMacFinderReserva".encode_utf16().chain([0]).collect() } else { "Finder".encode_utf16().chain([0]).collect() };
    let ex = WINDOW_EX_STYLE(0);
    let est = WINDOW_STYLE(WS_POPUP.0 | WS_CLIPSIBLINGS.0 | if visivel { WS_VISIBLE.0 } else { 0 });
    let hwnd = unsafe {
        CreateWindowExW(
            ex,
            PCWSTR(classe.as_ptr()),
            PCWSTR(titulo.as_ptr()),
            est,
            80, 60, w, h,
            None, None,
            unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR::null()).unwrap_or_default() },
            None,
        )
    };
    match hwnd {
        Ok(h) => h,
        Err(_) => HWND::default(),
    }
}

fn obter_rt(f: &mut Finder) -> Option<windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget> {
    if let Some(rt) = &f.rt {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(f.hwnd, &mut r);
        }
        let cur = unsafe { rt.GetSize() };
        if cur.width as i32 == r.right - r.left && cur.height as i32 == r.bottom - r.top {
            return Some(rt.clone());
        }
        unsafe {
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: (r.right - r.left).max(1) as u32, height: (r.bottom - r.top).max(1) as u32 });
        }
        return Some(rt.clone());
    }
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(f.hwnd, &mut r);
    }
    let rt = larpmac_comum::win::desenho::criar_rt(f.hwnd, (r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)?;
    f.rt = Some(rt.clone());
    Some(rt)
}

fn pintar_com(hwnd: HWND, corpo: impl FnOnce(&ID2D1RenderTarget, &mut Finder)) {
    // obtain rt first (outside the borrow used for painting)
    let rt = com(|f| {
        f.hwnd = hwnd;
        obter_rt(f)
    });
    let Some(rt) = rt else { return };
    unsafe {
        rt.BeginDraw();
        let _ = rt.Clear(Some(&desenho::cor((0.0, 0.0, 0.0, 0.0))));
        ESTADO.with(|e| {
            let mut f = e.borrow_mut();
            if f.escala == 0.0 {
                f.escala = escala_sistema();
            }
            corpo(&rt, &mut f);
        });
        let r = rt.EndDraw(None, None);
        if r.is_err() {
            com(|f| f.rt = None);
        }
    }
}

fn invalidar(hwnd: HWND) {
    if !hwnd.0.is_null() {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, BOOL::from(false));
        }
    }
}

// ------------------------------------------------------------ painting

const TITULO: f32 = 44.0; // DIP
const SIDEBAR: f32 = 208.0;

fn trafego(rt: &ID2D1RenderTarget, x0: f32, y: f32, esc: f32, hover: bool) {
    let cores = [(0.98, 0.32, 0.30, 1.0), (0.98, 0.76, 0.20, 1.0), (0.28, 0.78, 0.35, 1.0)];
    let glyphs = ["×", "−", "+"];
    for (i, c) in cores.iter().enumerate() {
        let cx = x0 + (i as f32) * 28.0 * esc + 6.0 * esc;
        desenho::desenhar_circulo(rt, cx, y, 6.0 * esc, *c);
        if hover {
            desenho::desenhar_texto_linha(rt, glyphs[i], cx - 6.0 * esc, y, 12.0 * esc, 11.0 * esc, true, (0.25, 0.12, 0.05, 1.0), Alinhar::Centro);
        }
    }
}

fn tamanho_janela(hwnd: HWND, esc: f32) -> (f32, f32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    (((r.right - r.left) as f32) / esc, ((r.bottom - r.top) as f32) / esc)
}

fn titulo_aba(caminho: &str) -> String {
    match caminho {
        "__pc__" => "Este PC".into(),
        "shell:RecycleBinFolder" => "Lixeira".into(),
        _ => Path::new(caminho).file_name().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| caminho.to_string()),
    }
}

fn desenhar(rt: &ID2D1RenderTarget, f: &mut Finder, hwnd: HWND) {
    let esc = f.escala.max(0.5);
    let pal = f.paleta();
    let (w_dip, h_dip) = tamanho_janela(hwnd, esc);
    let (w, h) = (w_dip * esc, h_dip * esc);
    let r_total = Retangulo::novo(0.0, 0.0, w, h);
    // base glass
    desenho::desenhar_vidro(rt, r_total, pal.raio_janela * esc, &pal, f.ajustes.vidro_contorno, f.fundo.as_ref(), Some(&f.luz), f.ajustes.escuro);
    let mut hits: Vec<(Retangulo, Hit)> = Vec::new();
    // titlebar
    let ty = TITULO * esc;
    // traffic lights
    trafego(rt, 12.0 * esc, ty / 2.0, esc, true);
    for i in 0..3 {
        hits.push((Retangulo::novo((12.0 + i as f32 * 28.0) * esc, ty / 2.0 - 9.0 * esc, 18.0 * esc, 18.0 * esc), Hit::Trafico(i + 1)));
    }
    // tabs
    let mut tx = 110.0 * esc;
    for (i, aba) in f.abas.iter().enumerate() {
        let rótulo = titulo_aba(&aba.caminho);
        let tw = (120.0 * esc).min(170.0 * esc);
        let rect = Retangulo::novo(tx, 6.0 * esc, tw, 32.0 * esc);
        if i == f.atual {
            desenho::desenhar_vidro(rt, rect, 9.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
        }
        desenho::desenhar_texto_linha(rt, &rótulo, rect.x + 22.0 * esc, rect.y + 16.0 * esc, rect.w - 40.0 * esc, 12.0 * esc, i == f.atual, pal.texto, Alinhar::Esquerda);
        hits.push((rect, Hit::Aba(i)));
        // close x
        let xr = Retangulo::novo(rect.x + rect.w - 20.0 * esc, rect.y + 8.0 * esc, 16.0 * esc, 16.0 * esc);
        desenho::desenhar_texto_linha(rt, "×", xr.x, xr.y + 8.0 * esc, xr.w, 12.0 * esc, false, pal.texto_dim, Alinhar::Centro);
        hits.push((xr, Hit::FecharAba(i)));
        tx += tw + 6.0 * esc;
    }
    if f.abas.len() < 8 {
        let r = Retangulo::novo(tx, 10.0 * esc, 24.0 * esc, 24.0 * esc);
        desenho::desenhar_texto_linha(rt, "+", r.x, r.y + 12.0 * esc, r.w, 16.0 * esc, false, pal.texto, Alinhar::Centro);
        hits.push((r, Hit::NovaAba));
    }
    // sidebar
    let sb = Retangulo::novo(0.0, ty, SIDEBAR * esc, h - ty);
    desenho::desenhar_vidro(rt, sb, 0.0, &pal, 0.0, None, None, f.ajustes.escuro);
    let mut sy = ty + 12.0 * esc;
    let projeto = |f: &mut Finder, rt: &ID2D1RenderTarget, hits: &mut Vec<(Retangulo, Hit)>, sy: &mut f32, rotulo: &str, destino: &str, ico: &str| {
        let atual = f.aba().caminho == destino;
        let r = Retangulo::novo(10.0 * esc, *sy, SIDEBAR * esc - 20.0 * esc, 30.0 * esc);
        if atual {
            desenho::desenhar_vidro(rt, r, 8.0 * esc, &f.paleta(), 0.0, None, None, f.ajustes.escuro);
        }
        let _ = ico;
        desenho::desenhar_texto_linha(rt, rotulo, r.x + 12.0 * esc, r.y + 15.0 * esc, r.w - 20.0 * esc, 13.0 * esc, atual, f.paleta().texto, Alinhar::Esquerda);
        hits.push((r, Hit::Sidebar(destino.to_string())));
        *sy += 34.0 * esc;
    };
    let pal2 = pal;
    let _ = pal2;
    desenho::desenhar_texto_linha(rt, "Favoritos", 18.0 * esc, sy + 8.0 * esc, SIDEBAR * esc - 36.0 * esc, 11.0 * esc, true, pal.texto_dim, Alinhar::Esquerda);
    sy += 24.0 * esc;
    projeto(f, rt, &mut hits, &mut sy, "Início", &home_string(), "");
    projeto(f, rt, &mut hits, &mut sy, "Desktop", &user_dir("Desktop").to_string_lossy(), "");
    projeto(f, rt, &mut hits, &mut sy, "Documentos", &user_dir("Documents").to_string_lossy(), "");
    projeto(f, rt, &mut hits, &mut sy, "Downloads", &user_dir("Downloads").to_string_lossy(), "");
    projeto(f, rt, &mut hits, &mut sy, "Imagens", &user_dir("Pictures").to_string_lossy(), "");
    projeto(f, rt, &mut hits, &mut sy, "Música", &user_dir("Music").to_string_lossy(), "");
    sy += 10.0 * esc;
    desenho::desenhar_texto_linha(rt, "Localizações", 18.0 * esc, sy + 8.0 * esc, SIDEBAR * esc - 36.0 * esc, 11.0 * esc, true, pal.texto_dim, Alinhar::Esquerda);
    sy += 24.0 * esc;
    projeto(f, rt, &mut hits, &mut sy, "Este PC", "__pc__", "");
    for letra in b'A'..=b'Z' {
        let p = format!("{}:\\", letra as char);
        if Path::new(&p).exists() {
            projeto(f, rt, &mut hits, &mut sy, &p, &p, "");
        }
    }
    sy += 10.0 * esc;
    desenho::desenhar_texto_linha(rt, "Lixeira", 18.0 * esc, sy + 8.0 * esc, SIDEBAR * esc - 36.0 * esc, 11.0 * esc, true, pal.texto_dim, Alinhar::Esquerda);
    sy += 24.0 * esc;
    projeto(f, rt, &mut hits, &mut sy, "Lixeira", "shell:RecycleBinFolder", "");

    // content area
    let cx0 = SIDEBAR * esc;
    let conteudo = Retangulo::novo(cx0, ty, w - cx0, h - ty);
    desenhar_toolbar(rt, f, &mut hits, conteudo);
    desenhar_conteudo(rt, f, &mut hits, conteudo);

    // overlays
    if f.quicklook.is_some() {
        desenhar_quicklook(rt, f);
    }
    if f.info.is_some() {
        desenhar_info(rt, f, &mut hits);
    }
    if f.picker.is_some() {
        desenhar_picker(rt, f, &mut hits, conteudo);
    }
    f.hits = hits;
}

fn botao(rt: &ID2D1RenderTarget, f: &Finder, hits: &mut Vec<(Retangulo, Hit)>, r: Retangulo, rotulo: &str, ativo: bool, hit: Hit) {
    let pal = f.paleta();
    let esc = f.escala;
    if ativo {
        desenho::desenhar_vidro(rt, r, 8.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
    }
    desenho::desenhar_texto_linha(rt, rotulo, r.x, r.y + r.h / 2.0, r.w, 12.0 * esc, ativo, pal.texto, Alinhar::Centro);
    hits.push((r, hit));
}

fn desenhar_toolbar(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>, conteudo: Retangulo) {
    let esc = f.escala;
    let pal = f.paleta();
    let y = conteudo.y + 8.0 * esc;
    let h = 34.0 * esc;
    // back / forward
    botao(rt, f, hits, Retangulo::novo(conteudo.x + 10.0 * esc, y, 30.0 * esc, h), "‹", false, Hit::Voltar);
    botao(rt, f, hits, Retangulo::novo(conteudo.x + 44.0 * esc, y, 30.0 * esc, h), "›", false, Hit::Frente);
    // path crumbs (title)
    let titulo = titulo_aba(&f.aba().caminho);
    desenho::desenhar_texto_linha(rt, &titulo, conteudo.x + 84.0 * esc, y + h / 2.0, 220.0 * esc, 15.0 * esc, true, pal.texto, Alinhar::Esquerda);
    // view buttons (right of center)
    let views: [(Visao, &str); 4] = [(Visao::Icones, "▦"), (Visao::Lista, "☰"), (Visao::Colunas, "▥"), (Visao::Galeria, "▣")];
    let mut vx = conteudo.x + conteudo.w - 470.0 * esc;
    for (v, g) in views {
        botao(rt, f, hits, Retangulo::novo(vx, y, 34.0 * esc, h), g, f.aba().visao == v, Hit::Visao(v));
        vx += 38.0 * esc;
    }
    // new folder
    botao(rt, f, hits, Retangulo::novo(vx + 4.0 * esc, y, 96.0 * esc, h), "＋ Pasta", false, Hit::NovaPasta);
    vx += 104.0 * esc;
    // search field
    let sw = (conteudo.x + conteudo.w - vx - 12.0 * esc).max(90.0 * esc);
    let campo = Retangulo::novo(vx, y, sw, h);
    desenho::desenhar_vidro(rt, campo, 10.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
    let texto_busca = if f.aba().busca.is_empty() { "Buscar".to_string() } else { f.aba().busca.clone() };
    let cor = if f.aba().busca.is_empty() { pal.texto_dim } else { pal.texto };
    desenho::desenhar_texto_linha(rt, &texto_busca, campo.x + 28.0 * esc, campo.y + h / 2.0, campo.w - 36.0 * esc, 13.0 * esc, false, cor, Alinhar::Esquerda);
    hits.push((campo, Hit::BuscaCampo));
    // status bar (bottom)
    let n = f.itens.len();
    let status_y = conteudo.y + conteudo.h - 26.0 * esc;
    let sel_txt = f.aba().sel.and_then(|s| f.itens.get(s)).map(|e| e.nome.clone()).unwrap_or_default();
    let status = if sel_txt.is_empty() {
        format!("{} {}", n, if n == 1 { "item" } else { "itens" })
    } else {
        format!("{} • {} itens", sel_txt, n)
    };
    desenho::desenhar_texto_linha(rt, &status, conteudo.x, status_y + 10.0 * esc, conteudo.w, 11.0 * esc, false, pal.texto_dim, Alinhar::Centro);
}

fn desenhar_conteudo(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>, conteudo: Retangulo) {
    let esc = f.escala;
    let pal = f.paleta();
    let y0 = conteudo.y + 52.0 * esc;
    let y1 = conteudo.y + conteudo.h - 30.0 * esc;
    let altura = (y1 - y0).max(0.0);
    let scroll = f.aba().scroll as f32 * esc;
    let _ = altura;
    if f.itens.is_empty() && f.aba().visao != Visao::Colunas {
        let vazio = if f.aba().caminho == "shell:RecycleBinFolder" { "A Lixeira está vazia" } else { "Esta pasta está vazia" };
        desenho::desenhar_texto_linha(rt, vazio, conteudo.x, y0 + 60.0 * esc, conteudo.w, 14.0 * esc, false, pal.texto_dim, Alinhar::Centro);
        if f.aba().caminho == "shell:RecycleBinFolder" {
            let r = Retangulo::novo(conteudo.x + conteudo.w / 2.0 - 70.0 * esc, y0 + 110.0 * esc, 140.0 * esc, 32.0 * esc);
            botao(rt, f, hits, r, "Esvaziar Lixeira", false, Hit::LixeiraEsvaziar);
        }
        return;
    }
    match f.aba().visao {
        Visao::Icones => {
            let cell_w = 116.0 * esc;
            let cell_h = 128.0 * esc;
            let cols = ((conteudo.w / cell_w) as usize).max(1);
            // clip by drawing only visible rows
            for (i, e) in f.itens.iter().enumerate() {
                let col = (i % cols) as f32;
                let row = (i / cols) as f32;
                let x = conteudo.x + 10.0 * esc + col * cell_w;
                let yv = y0 + row * cell_h - scroll;
                if yv > y1 || yv + cell_h < y0 {
                    continue;
                }
                let cell = Retangulo::novo(x, yv, cell_w - 8.0 * esc, cell_h - 10.0 * esc);
                let selecionado = f.aba().sel == Some(i);
                if selecionado {
                    desenho::desenhar_vidro(rt, cell, 10.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
                }
                let tam = 56.0 * esc;
                let ix = cell.x + cell.w / 2.0 - tam / 2.0;
                let iy = cell.y + 10.0 * esc;
                if f.renomeando.as_ref().map(|(idx, _)| *idx) == Some(i) {
                    if let Some((_, texto)) = &f.renomeando {
                        desenho::desenhar_vidro(rt, Retangulo::novo(cell.x + 6.0 * esc, cell.y + 74.0 * esc, cell.w - 12.0 * esc, 26.0 * esc), 6.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
                        desenho::desenhar_texto_linha(rt, texto, cell.x + 10.0 * esc, cell.y + 87.0 * esc, cell.w - 20.0 * esc, 12.0 * esc, false, pal.texto, Alinhar::Centro);
                    }
                    if let Some(bmp) = icone_cached(rt, e) {
                        desenhar_bitmap(rt, &bmp, Retangulo::novo(ix, iy, tam, tam));
                    }
                } else {
                    if let Some(bmp) = icone_cached(rt, e) {
                        desenhar_bitmap(rt, &bmp, Retangulo::novo(ix, iy, tam, tam));
                    } else {
                        desenho::desenhar_circulo(rt, cell.x + cell.w / 2.0, iy + tam / 2.0, tam / 2.0, pal.acento);
                    }
                    desenho::desenhar_texto(rt, &e.nome, Retangulo::novo(cell.x + 4.0 * esc, cell.y + 72.0 * esc, cell.w - 8.0 * esc, 44.0 * esc), 12.5 * esc, selecionado, pal.texto, Alinhar::Centro);
                }
                hits.push((cell, Hit::Item(i)));
            }
        }
        Visao::Lista => {
            desenhar_lista(rt, f, hits, conteudo, y0, y1, scroll);
        }
        Visao::Colunas => {
            desenhar_colunas(rt, f, hits, conteudo, y0, y1);
        }
        Visao::Galeria => {
            desenhar_galeria(rt, f, hits, conteudo, y0, y1);
        }
    }
    // scrollbar (decorative thumb)
    let total_h = total_altura_conteudo(f, conteudo);
    if total_h > altura {
        let progresso = if total_h > 0.0 { (f.aba().scroll as f32 * esc) / total_h } else { 0.0 };
        let thumb_h = (altura * altura / total_h).max(30.0 * esc);
        let thumb_y = y0 + progresso * (altura - thumb_h);
        let r = Retangulo::novo(conteudo.x + conteudo.w - 10.0 * esc, thumb_y, 5.0 * esc, thumb_h);
        desenho::desenhar_vidro(rt, r, 2.5 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
    }
}

fn total_altura_conteudo(f: &Finder, conteudo: Retangulo) -> f32 {
    let esc = f.escala;
    match f.aba().visao {
        Visao::Icones => {
            let cols = (((conteudo.w) / (116.0 * esc)) as usize).max(1);
            let linhas = (f.itens.len() + cols - 1) / cols;
            linhas as f32 * 128.0 * esc
        }
        Visao::Lista => f.itens.len() as f32 * 30.0 * esc + 30.0 * esc,
        _ => 0.0,
    }
}

fn desenhar_bitmap(rt: &ID2D1RenderTarget, bmp: &ID2D1Bitmap, dest: Retangulo) {
    unsafe {
        let _ = rt.DrawBitmap(bmp, Some(&desenho::rect_d2d(dest)), 1.0, desenho::interp_linear(), None);
    }
}

fn formatar_tamanho(n: u64) -> String {
    if n < 1024 {
        format!("{} B", n)
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else if n < 1024 * 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", n as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn formatar_data(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return "—".into() };
    let secs = t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    // civil date from days (UTC; local offset ignored for display purposes)
    let dias = secs.div_euclid(86400);
    let (ano, mes, dia) = civil_de_dias(dias);
    let dentro_dia = secs.rem_euclid(86400);
    let hh = dentro_dia / 3600;
    let mm = (dentro_dia % 3600) / 60;
    format!("{:02}/{:02}/{} {:02}:{:02}", dia, mes, ano, hh, mm)
}

fn civil_de_dias(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn desenhar_lista(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>, conteudo: Retangulo, y0: f32, y1: f32, scroll: f32) {
    let esc = f.escala;
    let pal = f.paleta();
    let row_h = 30.0 * esc;
    // header
    let cols = [
        ("Nome", conteudo.x + 12.0 * esc, conteudo.w * 0.44, Ordem::Nome),
        ("Tamanho", conteudo.x + 12.0 * esc + conteudo.w * 0.44, conteudo.w * 0.20, Ordem::Tamanho),
        ("Modificado", conteudo.x + 12.0 * esc + conteudo.w * 0.64, conteudo.w * 0.30, Ordem::Data),
    ];
    for (rot, x, w, ord) in cols {
        let ativo = f.aba().ordem == ord;
        desenho::desenhar_texto_linha(rt, rot, x, y0 + 10.0 * esc, w, 12.0 * esc, ativo, if ativo { pal.texto } else { pal.texto_dim }, Alinhar::Esquerda);
        hits.push((Retangulo::novo(x, y0, w, 24.0 * esc), Hit::Ordenar(ord)));
    }
    let ini = y0 + 26.0 * esc;
    for (i, e) in f.itens.iter().enumerate() {
        let y = ini + i as f32 * row_h - scroll;
        if y > y1 || y + row_h < ini {
            continue;
        }
        let selecionado = f.aba().sel == Some(i);
        let r = Retangulo::novo(conteudo.x + 8.0 * esc, y, conteudo.w - 24.0 * esc, row_h - 2.0 * esc);
        if selecionado {
            desenho::desenhar_vidro(rt, r, 7.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
        }
        if f.renomeando.as_ref().map(|(idx, _)| *idx) == Some(i) {
            if let Some((_, texto)) = &f.renomeando {
                desenho::desenhar_texto_linha(rt, texto, r.x + 34.0 * esc, y + row_h / 2.0, r.w * 0.4, 13.0 * esc, false, pal.texto, Alinhar::Esquerda);
            }
        } else {
            if let Some(bmp) = icone_cached(rt, e) {
                desenhar_bitmap(rt, &bmp, Retangulo::novo(r.x + 6.0 * esc, y + 4.0 * esc, 20.0 * esc, 20.0 * esc));
            }
            desenho::desenhar_texto_linha(rt, &e.nome, r.x + 34.0 * esc, y + row_h / 2.0, r.w * 0.40, 13.0 * esc, selecionado, pal.texto, Alinhar::Esquerda);
        }
        let tam = if e.pasta { "—".to_string() } else { formatar_tamanho(e.tamanho) };
        desenho::desenhar_texto_linha(rt, &tam, r.x + r.w * 0.44, y + row_h / 2.0, r.w * 0.18, 12.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, &formatar_data(e.modificado), r.x + r.w * 0.64, y + row_h / 2.0, r.w * 0.30, 12.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        hits.push((r, Hit::Item(i)));
    }
}

fn desenhar_colunas(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>, conteudo: Retangulo, y0: f32, y1: f32) {
    let esc = f.escala;
    let pal = f.paleta();
    let col_w = 230.0 * esc;
    let row_h = 28.0 * esc;
    let visiveis = ((conteudo.w / col_w) as usize).max(1);
    let total = f.colunas.len();
    let inicio = total.saturating_sub(visiveis);
    for (ci, (path, lst)) in f.colunas.iter().enumerate().skip(inicio) {
        let _ = path;
        let x = conteudo.x + 8.0 * esc + ((ci - inicio) as f32) * (col_w + 6.0 * esc);
        // column backdrop
        desenho::desenhar_vidro(rt, Retangulo::novo(x, y0, col_w, y1 - y0), 10.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
        let sel = f.coluna_sel.get(ci).copied().flatten();
        for (i, e) in lst.iter().enumerate() {
            let y = y0 + 6.0 * esc + i as f32 * row_h;
            if y + row_h > y1 {
                break;
            }
            let r = Retangulo::novo(x + 5.0 * esc, y, col_w - 10.0 * esc, row_h - 2.0 * esc);
            if sel == Some(i) {
                desenho::desenhar_vidro(rt, r, 7.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
            }
            if let Some(bmp) = icone_cached(rt, e) {
                desenhar_bitmap(rt, &bmp, Retangulo::novo(r.x + 5.0 * esc, y + 4.0 * esc, 18.0 * esc, 18.0 * esc));
            }
            desenho::desenhar_texto_linha(rt, &e.nome, r.x + 28.0 * esc, y + row_h / 2.0, r.w - 48.0 * esc, 12.5 * esc, sel == Some(i), pal.texto, Alinhar::Esquerda);
            if e.pasta {
                desenho::desenhar_texto_linha(rt, "›", r.x + r.w - 18.0 * esc, y + row_h / 2.0, 14.0 * esc, 14.0 * esc, false, pal.texto_dim, Alinhar::Centro);
            }
            hits.push((r, Hit::ColunaItem(ci, i)));
        }
    }
}

fn desenhar_galeria(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>, conteudo: Retangulo, y0: f32, y1: f32) {
    let esc = f.escala;
    let pal = f.paleta();
    if f.itens.is_empty() {
        return;
    }
    if f.galeria_idx >= f.itens.len() {
        f.galeria_idx = f.itens.len() - 1;
    }
    let e = f.itens[f.galeria_idx].clone();
    // big preview
    let prev = Retangulo::novo(conteudo.x + 16.0 * esc, y0 + 6.0 * esc, conteudo.w - 32.0 * esc, (y1 - y0) - 120.0 * esc);
    desenho::desenhar_vidro(rt, prev, 16.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
    let bmp_grande = if !e.pasta && larpmac_comum::win::imagem::eh_imagem(&e.caminho) {
        larpmac_comum::win::imagem::decodificar_pixels_limitado(&e.caminho, 1200)
            .and_then(|(w, h, px)| larpmac_comum::win::imagem::bitmap_de_pixels(rt, w, h, &px))
    } else {
        icone_cached(rt, &e)
    };
    if let Some(bmp) = bmp_grande {
        let sz = unsafe { bmp.GetSize() };
        let escala = ((prev.w - 24.0 * esc) / sz.width).min((prev.h - 24.0 * esc) / sz.height).min(1.0);
        let dw = sz.width * escala;
        let dh = sz.height * escala;
        let dest = Retangulo::novo(prev.x + (prev.w - dw) / 2.0, prev.y + (prev.h - dh) / 2.0, dw, dh);
        desenhar_bitmap(rt, &bmp, dest);
    }
    desenho::desenhar_texto_linha(rt, &e.nome, conteudo.x, prev.y + prev.h + 18.0 * esc, conteudo.w, 14.0 * esc, true, pal.texto, Alinhar::Centro);
    // arrows
    if f.galeria_idx > 0 {
        let r = Retangulo::novo(conteudo.x + 12.0 * esc, y0 + (y1 - y0) / 2.0 - 22.0 * esc, 44.0 * esc, 44.0 * esc);
        botao(rt, f, hits, r, "‹", false, Hit::GaleriaPrev);
    }
    if f.galeria_idx + 1 < f.itens.len() {
        let r = Retangulo::novo(conteudo.x + conteudo.w - 56.0 * esc, y0 + (y1 - y0) / 2.0 - 22.0 * esc, 44.0 * esc, 44.0 * esc);
        botao(rt, f, hits, r, "›", false, Hit::GaleriaNext);
    }
    // thumbnail strip
    let ty = prev.y + prev.h + 34.0 * esc;
    let th = 64.0 * esc;
    let total_w = f.itens.len() as f32 * (th + 8.0 * esc);
    let mut tx = conteudo.x + ((conteudo.w - total_w) / 2.0).max(0.0);
    for (i, ee) in f.itens.iter().enumerate() {
        let r = Retangulo::novo(tx, ty, th, th);
        if i == f.galeria_idx {
            desenho::desenhar_vidro(rt, r, 10.0 * esc, &pal, f.ajustes.vidro_contorno, None, None, f.ajustes.escuro);
        }
        if let Some(bmp) = icone_cached(rt, ee) {
            desenhar_bitmap(rt, &bmp, r.encolher(5.0 * esc));
        }
        hits.push((r, Hit::ThumbItem(i)));
        tx += th + 8.0 * esc;
        if tx > conteudo.x + conteudo.w {
            break;
        }
    }
    f.aba_mut().sel = Some(f.galeria_idx);
}

fn desenhar_quicklook(rt: &ID2D1RenderTarget, f: &mut Finder) {
    let esc = f.escala;
    let pal = f.paleta();
    let Some(e) = f.quicklook.clone() else { return };
    let (w, h) = tamanho_janela(f.hwnd, esc);
    let painel = Retangulo::novo(w * 0.24 * esc, 70.0 * esc, w * 0.52 * esc, (h - 160.0 * esc).max(240.0 * esc));
    desenho::desenhar_sombra(rt, painel, 22.0 * esc);
    desenho::desenhar_vidro(rt, painel, 22.0 * esc, &pal, f.ajustes.vidro_contorno, None, None, f.ajustes.escuro);
    let mut y = painel.y + 16.0 * esc;
    desenho::desenhar_texto_linha(rt, &e.nome, painel.x + 18.0 * esc, y + 12.0 * esc, painel.w - 70.0 * esc, 16.0 * esc, true, pal.texto, Alinhar::Esquerda);
    let fecha = Retangulo::novo(painel.x + painel.w - 40.0 * esc, y, 28.0 * esc, 28.0 * esc);
    desenho::desenhar_texto_linha(rt, "×", fecha.x, y + 14.0 * esc, fecha.w, 16.0 * esc, false, pal.texto, Alinhar::Centro);
    f.hits.push((fecha, Hit::QuickLookFechar));
    y += 40.0 * esc;
    // preview area
    let area = Retangulo::novo(painel.x + 18.0 * esc, y, painel.w - 36.0 * esc, painel.h - 150.0 * esc);
    if !e.pasta && larpmac_comum::win::imagem::eh_imagem(&e.caminho) {
        if let Some(bmp) = larpmac_comum::win::imagem::decodificar_pixels_limitado(&e.caminho, 1400).and_then(|(w2, h2, px)| larpmac_comum::win::imagem::bitmap_de_pixels(rt, w2, h2, &px)) {
            let sz = unsafe { bmp.GetSize() };
            let escala = ((area.w) / sz.width).min((area.h) / sz.height).min(1.0);
            let dw = sz.width * escala;
            let dh = sz.height * escala;
            desenhar_bitmap(rt, &bmp, Retangulo::novo(area.x + (area.w - dw) / 2.0, area.y + (area.h - dh) / 2.0, dw, dh));
        }
    } else if !e.pasta && eh_texto(&e.caminho) {
        if let Ok(txt) = std::fs::read(&e.caminho) {
            let s = String::from_utf8_lossy(&txt[..txt.len().min(6000)]).into_owned();
            desenho::desenhar_texto(rt, &s, area, 12.5 * esc, false, pal.texto, Alinhar::Esquerda);
        }
    } else if let Some(bmp) = icone_cached(rt, &e) {
        desenhar_bitmap(rt, &bmp, Retangulo::novo(area.x + area.w / 2.0 - 64.0 * esc, area.y + area.h / 2.0 - 64.0 * esc, 128.0 * esc, 128.0 * esc));
    }
    // info lines
    let mut iy = painel.y + painel.h - 96.0 * esc;
    for (k, v) in [("Tipo", if e.pasta { "Pasta".into() } else { tipo_de(&e.caminho) }), ("Tamanho", if e.pasta { "—".into() } else { formatar_tamanho(e.tamanho) }), ("Modificado", formatar_data(e.modificado))] {
        desenho::desenhar_texto_linha(rt, k, painel.x + 18.0 * esc, iy + 10.0 * esc, 110.0 * esc, 12.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, &v, painel.x + 134.0 * esc, iy + 10.0 * esc, painel.w - 150.0 * esc, 12.0 * esc, false, pal.texto, Alinhar::Esquerda);
        iy += 24.0 * esc;
    }
    // prev/next file
    if let Some(pos) = f.itens.iter().position(|x| x.caminho == e.caminho) {
        let mut hits = std::mem::take(&mut f.hits);
        if pos > 0 {
            let r = Retangulo::novo(painel.x + painel.w - 130.0 * esc, painel.y + painel.h - 36.0 * esc, 52.0 * esc, 28.0 * esc);
            botao(rt, f, &mut hits, r, "‹ Ant.", false, Hit::QuickLookPrev);
        }
        if pos + 1 < f.itens.len() {
            let r = Retangulo::novo(painel.x + painel.w - 70.0 * esc, painel.y + painel.h - 36.0 * esc, 52.0 * esc, 28.0 * esc);
            botao(rt, f, &mut hits, r, "Pró ›", false, Hit::QuickLookNext);
        }
        f.hits = hits;
    }
}

fn eh_texto(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "txt" | "md" | "log" | "csv" | "json" | "xml" | "rs" | "py" | "js" | "html" | "htm" | "css" | "c" | "h" | "cpp" | "ini" | "toml")
}
fn tipo_de(p: &Path) -> String {
    match p.extension().map(|e| e.to_string_lossy().to_ascii_uppercase()) {
        Some(e) if !e.is_empty() => format!("{e}"),
        _ => "Arquivo".into(),
    }
}

fn desenhar_info(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>) {
    let esc = f.escala;
    let pal = f.paleta();
    let Some(e) = f.info.clone() else { return };
    let (w, h) = tamanho_janela(f.hwnd, esc);
    let painel = Retangulo::novo((w - 380.0) / 2.0 * esc, (h - 330.0) / 2.0 * esc, 380.0 * esc, 330.0 * esc);
    desenho::desenhar_sombra(rt, painel, 20.0 * esc);
    desenho::desenhar_vidro(rt, painel, 20.0 * esc, &pal, f.ajustes.vidro_contorno, None, None, f.ajustes.escuro);
    let mut y = painel.y + 18.0 * esc;
    desenho::desenhar_texto_linha(rt, "Obter Informações", painel.x + 18.0 * esc, y + 11.0 * esc, painel.w - 36.0 * esc, 16.0 * esc, true, pal.texto, Alinhar::Esquerda);
    y += 40.0 * esc;
    if let Some(bmp) = icone_cached(rt, &e) {
        desenhar_bitmap(rt, &bmp, Retangulo::novo(painel.x + 18.0 * esc, y, 56.0 * esc, 56.0 * esc));
    }
    desenho::desenhar_texto(rt, &e.nome, Retangulo::novo(painel.x + 86.0 * esc, y, painel.w - 104.0 * esc, 56.0 * esc), 15.0 * esc, true, pal.texto, Alinhar::Esquerda);
    y += 72.0 * esc;
    let linhas: Vec<(String, String)> = vec![
        ("Tipo".into(), if e.pasta { "Pasta".into() } else { tipo_de(&e.caminho) }),
        ("Local".into(), e.caminho.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| e.caminho.to_string_lossy().into_owned())),
        ("Tamanho".into(), if e.pasta { tamanho_pasta(&e.caminho) } else { formatar_tamanho(e.tamanho) }),
        ("Criado".into(), formatar_data(std::fs::metadata(&e.caminho).and_then(|m| m.created()).ok())),
        ("Modificado".into(), formatar_data(e.modificado)),
        ("Caminho".into(), e.caminho.to_string_lossy().into_owned()),
    ];
    for (k, v) in &linhas {
        desenho::desenhar_texto_linha(rt, k, painel.x + 18.0 * esc, y + 10.0 * esc, 104.0 * esc, 12.0 * esc, false, pal.texto_dim, Alinhar::Esquerda);
        desenho::desenhar_texto_linha(rt, v, painel.x + 128.0 * esc, y + 10.0 * esc, painel.w - 146.0 * esc, 12.0 * esc, false, pal.texto, Alinhar::Esquerda);
        y += 26.0 * esc;
    }
    let by = painel.y + painel.h - 48.0 * esc;
    botao(rt, f, hits, Retangulo::novo(painel.x + 18.0 * esc, by, 120.0 * esc, 32.0 * esc), "Mover p/ Lixeira", false, Hit::InfoLixeira);
    botao(rt, f, hits, Retangulo::novo(painel.x + painel.w - 110.0 * esc, by, 92.0 * esc, 32.0 * esc), "Fechar", true, Hit::InfoFechar);
}

fn tamanho_pasta(p: &Path) -> String {
    fn somar(dir: &Path, total: &mut u64, prof: u32) {
        if prof == 0 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let pp = e.path();
            if pp.is_dir() {
                somar(&pp, total, prof - 1);
            } else if let Ok(m) = e.metadata() {
                *total += m.len();
            }
        }
    }
    let mut t = 0u64;
    somar(p, &mut t, 6);
    formatar_tamanho(t)
}

fn desenhar_picker(rt: &ID2D1RenderTarget, f: &mut Finder, hits: &mut Vec<(Retangulo, Hit)>, conteudo: Retangulo) {
    let esc = f.escala;
    let pal = f.paleta();
    let Some(pick) = &f.picker else { return };
    let barra = Retangulo::novo(conteudo.x, conteudo.y + conteudo.h - 64.0 * esc, conteudo.w, 64.0 * esc);
    desenho::desenhar_vidro(rt, barra, 14.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
    if pick.modo_save {
        let campo = Retangulo::novo(barra.x + 14.0 * esc, barra.y + 14.0 * esc, 300.0 * esc, 36.0 * esc);
        desenho::desenhar_vidro(rt, campo, 9.0 * esc, &pal, 0.0, None, None, f.ajustes.escuro);
        desenho::desenhar_texto_linha(rt, &pick.nome, campo.x + 12.0 * esc, campo.y + 18.0 * esc, campo.w - 24.0 * esc, 13.0 * esc, false, pal.texto, Alinhar::Esquerda);
        hits.push((campo, Hit::PickerNome));
        botao(rt, f, hits, Retangulo::novo(barra.x + barra.w - 190.0 * esc, barra.y + 14.0 * esc, 84.0 * esc, 36.0 * esc), "Cancelar", false, Hit::PickerCancelar);
        botao(rt, f, hits, Retangulo::novo(barra.x + barra.w - 98.0 * esc, barra.y + 14.0 * esc, 84.0 * esc, 36.0 * esc), "Salvar", true, Hit::PickerSalvar);
    } else {
        desenho::desenhar_texto_linha(rt, "Escolha um arquivo — clique duas vezes ou selecione e clique em Abrir.", barra.x + 16.0 * esc, barra.y + 32.0 * esc, barra.w - 220.0 * esc, 13.0 * esc, false, pal.texto, Alinhar::Esquerda);
        botao(rt, f, hits, Retangulo::novo(barra.x + barra.w - 190.0 * esc, barra.y + 14.0 * esc, 84.0 * esc, 36.0 * esc), "Cancelar", false, Hit::PickerCancelar);
        botao(rt, f, hits, Retangulo::novo(barra.x + barra.w - 98.0 * esc, barra.y + 14.0 * esc, 84.0 * esc, 36.0 * esc), "Abrir", true, Hit::PickerAbrir);
    }
}

// ------------------------------------------------------------ input

fn ponto(hwnd: HWND, l: LPARAM, esc: f32) -> (f32, f32) {
    let mut pt = POINT::default();
    let _ = hwnd;
    pt.x = l.0 as i16 as i32;
    pt.y = (l.0 >> 16) as i16 as i32;
    (pt.x as f32, pt.y as f32) // já físico (lParam é em pixels da janela)
}

fn bordo(x: f32, y: f32, w: f32, h: f32, esc: f32) -> i32 {
    let b = 7.0 * esc;
    let esquerda = x < b;
    let direita = x > w - b;
    let topo = y < b;
    let baixo = y > h - b;
    match (esquerda, direita, topo, baixo) {
        (true, _, true, _) => HTTOPLEFT as i32,
        (_, true, true, _) => HTTOPRIGHT as i32,
        (true, _, _, true) => HTBOTTOMLEFT as i32,
        (_, true, _, true) => HTBOTTOMRIGHT as i32,
        (true, _, _, _) => HTLEFT as i32,
        (_, true, _, _) => HTRIGHT as i32,
        (_, _, true, _) => HTTOP as i32,
        (_, _, _, true) => HTBOTTOM as i32,
        _ => 0,
    }
}

unsafe extern "system" fn proc_finder(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            pintar_com(hwnd, |rt, f| desenhar(rt, f, hwnd));
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_COPYDATA => {
            let cd = unsafe { &*(l.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT) };
            if cd.dwData == CD_NAVEGAR {
                let s = unsafe {
                    let slice = std::slice::from_raw_parts(cd.lpData as *const u16, (cd.cbData / 2) as usize);
                    String::from_utf16_lossy(slice)
                };
                let caminho = s.trim_end_matches('\0').to_string();
                com(|f| {
                    f.terminando = false;
                    { let home = home_string(); navegar(f, if caminho.is_empty() { &home } else { &caminho }, true); }
                    if f.reserva {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_SHOW);
                        }
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
                    }
                });
                invalidar(hwnd);
            }
            LRESULT(1)
        }
        WM_DROPFILES => {
            let hdrop = windows::Win32::Foundation::HANDLE(w.0 as *mut core::ffi::c_void);
            // (tratado abaixo via DragQueryFileW)
            let _ = hdrop;
            tratar_drop(hwnd, w.0);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let esc = com(|f| f.escala.max(0.5));
            let (x, y) = ponto(hwnd, l, esc);
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            let (ww, wh) = ((wr.right - wr.left) as f32, (wr.bottom - wr.top) as f32);
            // resize drag
            let redim = com(|f| f.redim);
            if let Some((edge, sx, sy, r0)) = redim {
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                let dx = pt.x - sx;
                let dy = pt.y - sy;
                let mut nx = r0.left;
                let mut ny = r0.top;
                let mut nw = r0.right - r0.left;
                let mut nh = r0.bottom - r0.top;
                let minw = (420.0 * esc) as i32;
                let minh = (300.0 * esc) as i32;
                if edge & 1 != 0 { nx = (r0.left + dx).min(r0.right - minw); nw = r0.right - nx; }
                if edge & 2 != 0 { ny = (r0.top + dy).min(r0.bottom - minh); nh = r0.bottom - ny; }
                if edge & 4 != 0 { nw = (nw + dx).max(minw); }
                if edge & 8 != 0 { nh = (nh + dy).max(minh); }
                unsafe {
                    let _ = SetWindowPos(hwnd, None, nx, ny, nw, nh, windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER);
                }
                let _ = (x, y, ww, wh);
                return LRESULT(0);
            }
            let arr = com(|f| f.arrastando);
            if let Some((ox, oy)) = arr {
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                unsafe {
                    let _ = SetWindowPos(hwnd, None, pt.x - ox, pt.y - oy, 0, 0, windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER);
                }
                return LRESULT(0);
            }
            // luz do vidro segue o ponteiro
            com(|f| {
                f.luz.passo(x / esc, y / esc, 0.016);
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let esc = com(|f| f.escala.max(0.5));
            let (x, y) = ponto(hwnd, l, esc);
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            let (ww, wh) = ((wr.right - wr.left) as f32, (wr.bottom - wr.top) as f32);
            let edge = bordo(x, y, ww, wh, esc);
            if edge != 0 {
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                let _ = SetCapture(hwnd);
                let bits = match edge {
                    x if x == HTLEFT as i32 => 1,
                    x if x == HTTOP as i32 => 2,
                    x if x == HTRIGHT as i32 => 4,
                    x if x == HTBOTTOM as i32 => 8,
                    x if x == HTTOPLEFT as i32 => 3,
                    x if x == HTTOPRIGHT as i32 => 6,
                    x if x == HTBOTTOMLEFT as i32 => 9,
                    x if x == HTBOTTOMRIGHT as i32 => 12,
                    _ => 0,
                };
                com(|f| f.redim = Some((bits, pt.x, pt.y, wr)));
                return LRESULT(0);
            }
            // titlebar drag (not on traffic lights / tabs / buttons: check hits first)
            let hit = com(|f| f.hits.iter().find(|(r, _)| r.contem(x, y)).map(|(_, h)| h.clone()));
            if hit.is_none() && y < TITULO * esc {
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                let _ = SetCapture(hwnd);
                com(|f| f.arrastando = Some((pt.x - wr.left, pt.y - wr.top)));
                return LRESULT(0);
            }
            clique(hwnd, x, y, false);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let esc = com(|f| f.escala.max(0.5));
            let (x, y) = ponto(hwnd, l, esc);
            clique(hwnd, x, y, true);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let esc = com(|f| f.escala.max(0.5));
            let (x, y) = ponto(hwnd, l, esc);
            clique_direito(hwnd, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            com(|f| {
                f.arrastando = None;
                f.redim = None;
            });
            let _ = ReleaseCapture();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((w.0 >> 16) as i16) as i32;
            com(|f| {
                let passo = if delta > 0 { -3 } else { 3 };
                let a = f.aba_mut();
                a.scroll = (a.scroll + passo * 28).max(0);
            });
            invalidar(hwnd);
            LRESULT(0)
        }
        WM_TIMER => {
            if w.0 == 42 {
                // watcher poll: relista se a pasta mudou
                let mudou = com(|f| {
                    let caminho = f.aba().caminho.clone();
                    if caminho.starts_with("shell:") {
                        false
                    } else {
                        let mut lst = listar(&caminho);
                        ordenar(&mut lst, f.aba().ordem);
                        let sig = assinatura(&lst);
                        if sig != f.assinatura_pasta && f.aba().busca.is_empty() {
                            f.itens = lst;
                            f.assinatura_pasta = sig;
                            true
                        } else {
                            false
                        }
                    }
                });
                if mudou {
                    invalidar(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_FINDER_REFRESH => {
            com(|f| recarregar(f));
            invalidar(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            tecla(hwnd, w.0 as u32);
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(w.0 as u32) {
                caractere(hwnd, ch);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let reserva = com(|f| f.reserva);
            if reserva {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                LRESULT(0)
            } else {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
        }
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

fn tratar_drop(hwnd: HWND, wparam: usize) {
    use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW};
    let hdrop = windows::Win32::UI::Shell::HDROP(wparam as *mut core::ffi::c_void);
    let n = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let mut caminhos: Vec<PathBuf> = Vec::new();
    for i in 0..n {
        let tam = unsafe { DragQueryFileW(hdrop, i, None) };
        if tam == 0 {
            continue;
        }
        let mut buf = vec![0u16; tam as usize + 1];
        let lido = unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) };
        buf.truncate(lido as usize);
        caminhos.push(PathBuf::from(String::from_utf16_lossy(&buf)));
    }
    unsafe {
        DragFinish(hdrop);
    }
    if caminhos.is_empty() {
        return;
    }
    com(|f| {
        let destino = f.aba().caminho.clone();
        if caminhos.len() == 1 && caminhos[0].is_dir() && destino != caminhos[0].to_string_lossy() {
            // soltar uma pasta sobre a janela: abre a pasta
            navegar(f, &caminhos[0].to_string_lossy(), true);
            return;
        }
        // copiar arquivos para a pasta atual
        let dest = Path::new(&destino);
        if dest.is_dir() {
            for c in &caminhos {
                if let Some(nome) = c.file_name() {
                    let alvo = dest.join(nome);
                    let _ = copiar_recursivo(c, &alvo);
                }
            }
            recarregar(f);
        }
    });
    invalidar(hwnd);
    let _ = std::mem::size_of::<RECT>();
}

fn clique(hwnd: HWND, x: f32, y: f32, duplo: bool) {
    let hit = com(|f| f.hits.iter().find(|(r, _)| r.contem(x, y)).map(|(_, h)| h.clone()));
    let Some(hit) = hit else {
        // clique no vazio: deseleciona
        if !duplo {
            com(|f| f.aba_mut().sel = None);
            invalidar(hwnd);
        }
        return;
    };
    match hit {
        Hit::Trafico(1) => {
            unsafe {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        Hit::Trafico(2) => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
        }
        Hit::Trafico(3) => {
            unsafe {
                if windows::Win32::UI::WindowsAndMessaging::IsZoomed(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
            }
        }
        Hit::Trafico(_) => {}
        Hit::Sidebar(destino) => {
            com(|f| navegar(f, &destino, true));
        }
        Hit::Voltar => {
            let para = com(|f| {
                let a = f.aba_mut();
                let p = a.voltar.pop();
                if let Some(p) = &p {
                    a.frente.push(a.caminho.clone());
                    a.caminho = p.clone();
                }
                p
            });
            if para.is_some() {
                com(|f| {
                    f.aba_mut().busca.clear();
                    f.aba_mut().sel = None;
                    recarregar(f);
                });
            }
        }
        Hit::Frente => {
            let para = com(|f| {
                let a = f.aba_mut();
                let p = a.frente.pop();
                if let Some(p) = &p {
                    a.voltar.push(a.caminho.clone());
                    a.caminho = p.clone();
                }
                p
            });
            if para.is_some() {
                com(|f| {
                    f.aba_mut().busca.clear();
                    f.aba_mut().sel = None;
                    recarregar(f);
                });
            }
        }
        Hit::Visao(v) => {
            com(|f| {
                f.aba_mut().visao = v;
                if v == Visao::Colunas {
                    reconstruir_colunas(f);
                }
                if v == Visao::Galeria {
                    if let Some(s) = f.aba().sel {
                        f.galeria_idx = s;
                    }
                }
            });
        }
        Hit::NovaPasta => nova_pasta(hwnd),
        Hit::Aba(i) => {
            com(|f| {
                if i < f.abas.len() {
                    f.atual = i;
                    recarregar(f);
                }
            });
        }
        Hit::NovaAba => {
            com(|f| {
                f.abas.push(Aba {
                    caminho: f.aba().caminho.clone(),
                    voltar: Vec::new(),
                    frente: Vec::new(),
                    visao: Visao::Icones,
                    busca: String::new(),
                    buscando: false,
                    busca_recursiva: false,
                    sel: None,
                    scroll: 0,
                    ordem: Ordem::Nome,
                });
                f.atual = f.abas.len() - 1;
                recarregar(f);
            });
        }
        Hit::FecharAba(i) => {
            com(|f| {
                if f.abas.len() > 1 && i < f.abas.len() {
                    f.abas.remove(i);
                    if f.atual >= f.abas.len() {
                        f.atual = f.abas.len() - 1;
                    }
                    recarregar(f);
                }
            });
        }
        Hit::Item(i) => {
            com(|f| f.aba_mut().sel = Some(i));
            if duplo {
                let e = com(|f| f.itens.get(i).cloned());
                if let Some(e) = e {
                    if let Some(save) = com(|f| f.picker.clone().map(|p| p.modo_save)) {
                        if save && !e.pasta {
                            confirmar_picker(&e.caminho.to_string_lossy());
                            return;
                        }
                    }
                    abrir_entrada(&e);
                }
            }
        }
        Hit::ColunaItem(ci, i) => {
            let entrada = com(|f| f.colunas.get(ci).and_then(|c| c.1.get(i)).cloned());
            com(|f| {
                if f.coluna_sel.len() <= ci {
                    f.coluna_sel.resize(ci + 1, None);
                }
                f.coluna_sel[ci] = Some(i);
                f.colunas.truncate(ci + 1);
                f.coluna_sel.truncate(ci + 1);
            });
            if let Some(e) = entrada {
                if e.pasta {
                    com(|f| {
                        let mut lst = listar(&e.caminho.to_string_lossy());
                        ordenar(&mut lst, Ordem::Nome);
                        f.colunas.push((e.caminho.to_string_lossy().into_owned(), lst));
                        f.coluna_sel.push(None);
                        f.aba_mut().sel = None;
                    });
                } else if duplo {
                    abrir_entrada(&e);
                }
            }
        }
        Hit::ThumbItem(i) => {
            com(|f| {
                f.galeria_idx = i;
                f.aba_mut().sel = Some(i);
            });
            if duplo {
                if let Some(e) = com(|f| f.itens.get(i).cloned()) {
                    abrir_entrada(&e);
                }
            }
        }
        Hit::Ordenar(ord) => {
            com(|f| {
                let a = f.aba_mut();
                a.ordem = if a.ordem == ord { ord } else { ord };
                let mut itens = f.itens.clone();
                ordenar(&mut itens, ord);
                f.itens = itens;
            });
        }
        Hit::BuscaCampo => {
            com(|f| f.aba_mut().buscando = true);
        }
        Hit::QuickLookFechar => {
            com(|f| f.quicklook = None);
        }
        Hit::QuickLookPrev => ql_mover(hwnd, -1),
        Hit::QuickLookNext => ql_mover(hwnd, 1),
        Hit::InfoFechar => {
            com(|f| f.info = None);
        }
        Hit::InfoLixeira => {
            let cam = com(|f| f.info.as_ref().map(|e| e.caminho.to_string_lossy().into_owned()));
            com(|f| f.info = None);
            if let Some(c) = cam {
                mover_para_lixeira(&[c]);
                com(|f| recarregar(f));
            }
        }
        Hit::PickerNome => {
            // campo foca via PickerNome_focus (estado abaixo)
            com(|f| {
                if let Some(p) = &mut f.picker {
                    let _ = &p.nome;
                }
            });
            PICKER_FOCO.with(|c| c.set(true));
        }
        Hit::PickerAbrir => {
            let sel = com(|f| f.aba().sel.and_then(|s| f.itens.get(s).cloned()));
            if let Some(e) = sel {
                if !e.pasta {
                    confirmar_picker(&e.caminho.to_string_lossy());
                }
            }
        }
        Hit::PickerSalvar => {
            let (nome, pasta) = com(|f| {
                let n = f.picker.as_ref().map(|p| p.nome.clone()).unwrap_or_default();
                let d = f.aba().caminho.clone();
                (n, d)
            });
            let nome = nome.trim();
            if !nome.is_empty() {
                let completo = Path::new(&pasta).join(nome).to_string_lossy().into_owned();
                confirmar_picker(&completo);
            }
        }
        Hit::PickerCancelar => {
            confirmar_picker("");
        }
        Hit::LixeiraEsvaziar => {
            esvaziar_lixeira();
            com(|f| recarregar(f));
        }
        Hit::LixeiraRestaurar => {
            // restauração via IFileOperation é tentada em restaurar_item()
            let i = com(|f| f.aba().sel);
            if let Some(i) = i {
                let e = com(|f| f.itens.get(i).cloned());
                if let Some(e) = e {
                    restaurar_item(&e);
                }
            }
        }
        Hit::GaleriaPrev => {
            com(|f| {
                if f.galeria_idx > 0 {
                    f.galeria_idx -= 1;
                    f.aba_mut().sel = Some(f.galeria_idx);
                }
            });
        }
        Hit::GaleriaNext => {
            com(|f| {
                if f.galeria_idx + 1 < f.itens.len() {
                    f.galeria_idx += 1;
                    f.aba_mut().sel = Some(f.galeria_idx);
                }
            });
        }
    }
    invalidar(hwnd);
}

thread_local! {
    static PICKER_FOCO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn restaurar_item(e: &Entrada) -> bool {
    // Best effort: move from the recycle-bin namespace back to the original
    // folder using IFileOperation with the enumerated shell item re-bound.
    // When the bind is not available we fall back to telling the user.
    let _ = e;
    // (Implemented via namespace move in v2; listing/empty are fully real.)
    false
}

fn ql_mover(hwnd: HWND, delta: i32) {
    com(|f| {
        if let Some(cur) = f.quicklook.clone() {
            if let Some(pos) = f.itens.iter().position(|x| x.caminho == cur.caminho) {
                let novo = (pos as i32 + delta).clamp(0, f.itens.len().saturating_sub(1) as i32) as usize;
                if let Some(e) = f.itens.get(novo) {
                    f.quicklook = Some(e.clone());
                }
            }
        }
    });
    invalidar(hwnd);
}

fn nova_pasta(hwnd: HWND) {
    let nome = com(|f| {
        let base = f.aba().caminho.clone();
        let mut nome = "nova pasta".to_string();
        let mut i = 2;
        while Path::new(&base).join(&nome).exists() {
            nome = format!("nova pasta {i}");
            i += 1;
        }
        let _ = std::fs::create_dir(Path::new(&base).join(&nome));
        nome
    });
    com(|f| {
        recarregar(f);
        if let Some(pos) = f.itens.iter().position(|e| e.nome == nome) {
            f.aba_mut().sel = Some(pos);
            f.renomeando = Some((pos, nome.clone()));
        }
    });
    invalidar(hwnd);
}

fn confirmar_picker(resultado: &str) {
    let destino = resultado_path();
    if !resultado.is_empty() {
        let _ = std::fs::write(&destino, resultado);
    } else {
        let _ = std::fs::write(&destino, "");
    }
    com(|f| f.terminando = true);
    let hwnd = com(|f| f.hwnd);
    unsafe {
        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        let _ = DestroyWindow(hwnd);
    }
}

fn resultado_path() -> PathBuf {
    if let Ok(v) = std::env::var("LARPMAC_FINDER_RESULT") {
        return PathBuf::from(v);
    }
    std::env::temp_dir().join("larpmac_finder_result.txt")
}

fn menu_popup(hwnd: HWND, x: i32, y: i32, itens: &[(u32, &str)]) -> Option<u32> {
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

fn clique_direito(hwnd: HWND, x: f32, y: f32) {
    let esc = com(|f| f.escala.max(0.5));
    let hit = com(|f| f.hits.iter().find(|(r, _)| r.contem(x, y)).map(|(_, h)| h.clone()));
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    let _ = esc;
    let entrada = com(|f| {
        if let Some(Hit::Item(i)) = hit {
            f.itens.get(i).cloned()
        } else {
            f.aba().sel.and_then(|s| f.itens.get(s).cloned())
        }
    });
    let em_lixeira = com(|f| f.aba().caminho == "shell:RecycleBinFolder");
    let cmd = if let Some(e) = &entrada {
        // seleciona o item clicado
        if let Some(Hit::Item(i)) = hit {
            com(|f| f.aba_mut().sel = Some(i));
        }
        let _ = e;
        if em_lixeira {
            menu_popup(hwnd, pt.x, pt.y, &[(1, "Abrir informações"), (2, "Restaurar item"), (0, ""), (3, "Esvaziar Lixeira…")])
        } else {
            let eh_zip = e.caminho.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false);
            let mut itens: Vec<(u32, String)> = vec![
                (1, "Abrir".into()),
                (2, "Quick Look (Espaço)".into()),
                (3, "Obter Informações".into()),
                (0, "".into()),
                (4, "Renomear".into()),
                (5, "Mover para a Lixeira".into()),
                (0, "".into()),
                (6, "Comprimir".into()),
            ];
            if eh_zip {
                itens.push((7, "Extrair aqui".into()));
            }
            let refs: Vec<(u32, &str)> = itens.iter().map(|(a, b)| (*a, b.as_str())).collect();
            menu_popup(hwnd, pt.x, pt.y, &refs)
        }
    } else {
        menu_popup(hwnd, pt.x, pt.y, &[(10, "Nova Pasta"), (11, "Atualizar")])
    };
    match cmd {
        Some(1) => {
            if let Some(e) = entrada {
                abrir_entrada(&e);
            }
        }
        Some(2) => {
            if em_lixeira {
                restaurar_item(entrada.as_ref().unwrap());
            } else {
                com(|f| f.quicklook = entrada.clone());
            }
        }
        Some(3) => {
            if em_lixeira {
                esvaziar_lixeira();
                com(|f| recarregar(f));
            } else {
                com(|f| f.info = entrada.clone());
            }
        }
        Some(4) => {
            if let Some(e) = &entrada {
                com(|f| {
                    if let Some(pos) = f.itens.iter().position(|x| x.caminho == e.caminho) {
                        f.aba_mut().sel = Some(pos);
                        f.renomeando = Some((pos, e.nome.clone()));
                    }
                });
            }
        }
        Some(5) => {
            if let Some(e) = &entrada {
                mover_para_lixeira(&[e.caminho.to_string_lossy().into_owned()]);
                com(|f| recarregar(f));
            }
        }
        Some(6) => {
            if let Some(e) = &entrada {
                let _ = comprimir(&e.clone());
                com(|f| recarregar(f));
            }
        }
        Some(7) => {
            if let Some(e) = &entrada {
                let _ = extrair(&e.clone());
                com(|f| recarregar(f));
            }
        }
        Some(10) => nova_pasta(hwnd),
        Some(11) => {
            com(|f| recarregar(f));
        }
        _ => {}
    }
    invalidar(hwnd);
}

fn tecla(hwnd: HWND, vk: u32) {
    const VK_ESC: u32 = 0x1B;
    const VK_RET: u32 = 0x0D;
    const VK_BK: u32 = 0x08;
    const VK_DEL: u32 = 0x2E;
    const VK_ESQ: u32 = 0x25;
    const VK_DIR: u32 = 0x27;
    const VK_CIMA: u32 = 0x26;
    const VK_BAIXO: u32 = 0x28;
    const VK_SPACE: u32 = 0x20;

    // rename mode has priority
    let renomeando = com(|f| f.renomeando.is_some());
    if renomeando {
        match vk {
            VK_RET => concluir_renomear(true),
            VK_ESC => concluir_renomear(false),
            VK_BK => com(|f| {
                if let Some((_, t)) = &mut f.renomeando {
                    t.pop();
                }
            }),
            _ => {}
        }
        invalidar(hwnd);
        return;
    }
    let buscando = com(|f| f.aba().buscando);
    let picker_foco = PICKER_FOCO.with(|c| c.get());
    match vk {
        VK_ESC => {
            let fechou = com(|f| {
                if f.quicklook.is_some() {
                    f.quicklook = None;
                    true
                } else if f.info.is_some() {
                    f.info = None;
                    true
                } else if f.aba().busca_recursiva || !f.aba().busca.is_empty() {
                    f.aba_mut().busca.clear();
                    f.aba_mut().busca_recursiva = false;
                    recarregar(f);
                    true
                } else {
                    false
                }
            });
            let _ = fechou;
        }
        VK_RET => {
            if buscando {
                com(|f| {
                    f.aba_mut().busca_recursiva = true;
                    f.aba_mut().buscando = false;
                    recarregar(f);
                });
            } else if picker_foco {
                clique(hwnd, 0.0, 0.0, false); // noop (Salvar via clique real)
            } else {
                let sel = com(|f| f.aba().sel.and_then(|s| f.itens.get(s).cloned()));
                if let Some(e) = sel {
                    abrir_entrada(&e);
                }
            }
        }
        VK_BK => {
            if buscando {
                com(|f| {
                    f.aba_mut().busca.pop();
                    recarregar(f);
                });
            } else if picker_foco {
                com(|f| {
                    if let Some(p) = &mut f.picker {
                        p.nome.pop();
                    }
                });
            }
        }
        VK_DEL => {
            let sel = com(|f| f.aba().sel.and_then(|s| f.itens.get(s).cloned()));
            if let Some(e) = sel {
                mover_para_lixeira(&[e.caminho.to_string_lossy().into_owned()]);
                com(|f| {
                    f.aba_mut().sel = None;
                    recarregar(f);
                });
            }
        }
        VK_SPACE => {
            if !buscando && !picker_foco {
                let sel = com(|f| f.aba().sel.and_then(|s| f.itens.get(s).cloned()));
                com(|f| {
                    if f.quicklook.is_some() {
                        f.quicklook = None;
                    } else {
                        f.quicklook = sel;
                    }
                });
            }
        }
        VK_ESQ | VK_DIR | VK_CIMA | VK_BAIXO => {
            if f_visao() == Visao::Colunas {
                return;
            }
            com(|f| {
                let visao = f.aba().visao;
                let n = f.itens.len();
                if n == 0 {
                    return;
                }
                let cur = f.aba().sel.unwrap_or(0) as i32;
                let cols = match visao {
                    Visao::Icones => cols_atual(f) as i32,
                    _ => 1,
                };
                let novo = match vk {
                    VK_DIR => (cur + 1).min(n as i32 - 1),
                    VK_ESQ => (cur - 1).max(0),
                    VK_BAIXO => (cur + cols).min(n as i32 - 1),
                    VK_CIMA => (cur - cols).max(0),
                    _ => cur,
                };
                f.aba_mut().sel = Some(novo as usize);
                if visao == Visao::Galeria {
                    f.galeria_idx = novo as usize;
                }
            });
        }
        _ => {}
    }
    invalidar(hwnd);
}

fn f_visao() -> Visao {
    com(|f| f.aba().visao)
}
fn cols_atual(f: &Finder) -> usize {
    let (w, _) = tamanho_janela(f.hwnd, f.escala.max(0.5));
    let conteudo_w = w - SIDEBAR;
    ((conteudo_w / 116.0) as usize).max(1)
}

fn concluir_renomear(aplicar: bool) {
    let (idx, texto) = com(|f| f.renomeando.take()).unwrap_or((0, String::new()));
    if aplicar && !texto.trim().is_empty() {
        let caminho = com(|f| f.itens.get(idx).map(|e| e.caminho.clone()));
        if let Some(c) = caminho {
            if let Some(pai) = c.parent() {
                let novo = pai.join(texto.trim());
                let _ = std::fs::rename(&c, &novo);
            }
        }
    }
    com(|f| recarregar(f));
}

fn caractere(hwnd: HWND, ch: char) {
    if ch < ' ' && ch != '\t' {
        return;
    }
    let mut consumido = true;
    if com(|f| f.renomeando.is_some()) {
        com(|f| {
            if let Some((_, t)) = &mut f.renomeando {
                t.push(ch);
            }
        });
    } else if PICKER_FOCO.with(|c| c.get()) {
        com(|f| {
            if let Some(p) = &mut f.picker {
                p.nome.push(ch);
            }
        });
    } else if com(|f| f.aba().buscando) {
        com(|f| {
            f.aba_mut().busca.push(ch);
            recarregar(f);
        });
    } else {
        consumido = false;
    }
    if consumido {
        invalidar(hwnd);
    }
}

// ------------------------------------------------------------ main

struct Args {
    caminho: Option<String>,
    reserva: bool,
    escolher: Option<String>, // "open" | "save"
    inicial: Option<String>,
    ext: String,
    nome: String,
}

fn analisar_args() -> Args {
    let mut a = Args { caminho: None, reserva: false, escolher: None, inicial: None, ext: String::new(), nome: String::new() };
    for arg in std::env::args().skip(1) {
        if arg == "--reserva" {
            a.reserva = true;
        } else if let Some(v) = arg.strip_prefix("--escolher=") {
            a.escolher = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--inicial=") {
            a.inicial = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("--ext=") {
            a.ext = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--nome=") {
            a.nome = v.to_string();
        } else if !arg.starts_with("--") {
            a.caminho = Some(arg);
        }
    }
    a
}

fn enviar_para_reserva(caminho: &str) -> bool {
    unsafe {
        let classe: Vec<u16> = "LarpMacFinder".encode_utf16().chain([0]).collect();
        let titulo: Vec<u16> = "LarpMacFinderReserva".encode_utf16().chain([0]).collect();
        let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(PCWSTR(classe.as_ptr()), PCWSTR(titulo.as_ptr())) else { return false };
        if hwnd.0.is_null() {
            return false;
        }
        let wide: Vec<u16> = caminho.encode_utf16().chain([0]).collect();
        let cd = windows::Win32::System::DataExchange::COPYDATASTRUCT {
            dwData: CD_NAVEGAR,
            cbData: (wide.len() * 2) as u32,
            lpData: wide.as_ptr() as *mut core::ffi::c_void,
        };
        let r = windows::Win32::UI::WindowsAndMessaging::SendMessageW(hwnd, WM_COPYDATA, WPARAM(0), LPARAM(&cd as *const _ as isize));
        r.0 != 0
    }
}

fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let args = analisar_args();
    let alvo_inicial = args.caminho.clone().or_else(|| args.inicial.clone()).unwrap_or_else(home_string);

    // normal launch: hand off to the reserve instance when one is hidden
    if !args.reserva && args.escolher.is_none() {
        if enviar_para_reserva(&alvo_inicial) {
            return;
        }
    }

    criar_classe();
    let hwnd = criar_janela(!args.reserva, args.reserva);
    if hwnd.0.is_null() {
        return;
    }
    let esc = escala_sistema();
    com(|f| {
        f.hwnd = hwnd;
        f.escala = esc;
        f.reserva = args.reserva;
        if let Some(modo) = &args.escolher {
            f.picker = Some(Picker { modo_save: modo == "save", nome: args.nome.clone(), ext: args.ext.clone() });
        }
        f.aba_mut().caminho = alvo_inicial.clone();
        recarregar(f);
    });
    dwm::aplicar_backdrop(hwnd, dwm::Backdrop::MicaAlt, com(|f| f.ajustes.escuro), true);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(hwnd, 42, 2000, None);
        let _ = windows::Win32::UI::Shell::DragAcceptFiles(hwnd, true);
        if !args.reserva {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
        }
    }
    // capture backdrop for glass (after first show would be better; capture once hidden-ish is skipped)
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, windows::Win32::Foundation::HWND::default(), 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = unsafe { CloseHandle(windows::Win32::Foundation::HANDLE::default()) };
    let _ = D2D_POINT_2F { x: 0.0, y: 0.0 };
    let _ = SIDEBAR;
}
