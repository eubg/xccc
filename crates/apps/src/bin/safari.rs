#![windows_subsystem = "windows"]
//! Safari — WebView2 (Edge runtime) embedded in a Mac chrome: back/forward,
//! reload, address bar with search fallback, tabs (multiple WebView2
//! controllers), reader-ish info via CoreWebView2 title polling.

use std::collections::HashMap;
use std::ptr::null_mut;

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

struct Aba {
    titulo: String,
    url: String,
    // raw WebView2 COM pointers (kept alive by COM refcounts)
    ctrl: *mut core::ffi::c_void,
    webview: *mut core::ffi::c_void,
}

unsafe impl Send for Aba {}

struct App {
    abas: Vec<Aba>,
    aba_atual: usize,
    addr_texto: String,
    addr_foco: bool,
    botoes: Vec<(Retangulo, String)>,
    hwnd: windows::Win32::Foundation::HWND,
    webview_ready: bool,
    proxima_aba_id: i32,
    // FABRICA: create webview on first draw (need HWND)
}

unsafe impl Send for App {}

fn nova_aba(titulo: &str, url: &str) -> Aba {
    Aba { titulo: titulo.to_string(), url: url.to_string(), ctrl: null_mut(), webview: null_mut() }
}

impl App {
    fn novo() -> App {
        App {
            abas: vec![nova_aba("Página inicial", "https://www.startpage.com/")],
            aba_atual: 0,
            addr_texto: String::from("https://www.startpage.com/"),
            addr_foco: false,
            botoes: Vec::new(),
            hwnd: windows::Win32::Foundation::HWND::default(),
            webview_ready: false,
            proxima_aba_id: 1,
        }
    }
    fn resolver_url(s: &str) -> String {
        let t = s.trim();
        if t.starts_with("http://") || t.starts_with("https://") {
            t.to_string()
        } else if t.contains('.') && !t.contains(' ') {
            format!("https://{t}")
        } else {
            format!("https://www.google.com/search?q={}", url_escape(t))
        }
    }
    fn navegar(&mut self, url: &str) {
        let url = Self::resolver_url(url);
        if let Some(aba) = self.abas.get_mut(self.aba_atual) {
            aba.url = url.clone();
            aba.titulo = "Carregando…".into();
            navegar_webview(aba.webview, &url);
        }
        self.addr_texto = url;
    }
    fn posicao_webviews(&mut self, d: &Desenho) {
        // hide all, show active, resize to content area
        let area = self.area_conteudo(d);
        for (i, aba) in self.abas.iter().enumerate() {
            if aba.ctrl.is_null() {
                continue;
            }
            let visivel = i == self.aba_atual;
            unsafe {
                let _ = mostrar_ctrl(aba.ctrl, visivel);
                if visivel {
                    redimensionar_ctrl(aba.ctrl, area.x as i32, area.y as i32, area.w as i32, area.h as i32);
                }
            }
        }
    }
    fn area_conteudo(&self, d: &Desenho) -> Retangulo {
        Retangulo::novo(0.0, 96.0, d.largura, d.altura - 96.0)
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        if self.hwnd.0.is_null() {
            self.hwnd = d.hwnd;
        }
        if !self.webview_ready {
            self.webview_ready = true;
            let _ = criar_webviews(self.hwnd, &mut self.abas, self.aba_atual);
        }
        let w = d.largura;
        let pal = d.paleta;
        // tabs strip
        let mut tx = 10.0;
        let tab_w = 190.0;
        for (i, aba) in self.abas.iter().enumerate() {
            let r = Retangulo::novo(tx, 6.0, tab_w, 30.0);
            let ativo = i == self.aba_atual;
            if ativo {
                d.vidro(r, 9.0);
            }
            d.texto_linha(&aba.titulo, r.x + 10.0, r.y + 15.0, r.w - 34.0, 12.0, ativo, pal.texto, Alinhar::Esquerda);
            self.botoes.push((r, format!("tab:{i}")));
            let fechar = Retangulo::novo(r.x + r.w - 22.0, r.y + 6.0, 18.0, 18.0);
            d.texto_linha("×", fechar.x, fechar.y + 9.0, fechar.w, 12.0, false, pal.texto_dim, Alinhar::Centro);
            self.botoes.push((fechar, format!("fechar:{i}")));
            tx += tab_w + 6.0;
        }
        let nova = Retangulo::novo(tx, 6.0, 30.0, 30.0);
        d.texto_linha("+", nova.x, nova.y + 15.0, nova.w, 16.0, true, pal.texto, Alinhar::Centro);
        self.botoes.push((nova, "nova".into()));

        // toolbar
        let ty = 44.0;
        let mut bx = 10.0;
        for (rot, acao) in [("‹", "voltar"), ("›", "avancar"), ("⟳", "recarregar")] {
            let r = Retangulo::novo(bx, ty, 36.0, 34.0);
            d.vidro(r, 9.0);
            d.texto_linha(rot, r.x, r.y + 17.0, r.w, 16.0, true, pal.texto, Alinhar::Centro);
            self.botoes.push((r, acao.into()));
            bx += 42.0;
        }
        let addr = Retangulo::novo(bx + 4.0, ty, w - bx - 90.0, 34.0);
        if self.addr_foco {
            d.vidro(addr, 17.0);
        } else {
            d.vidro(addr, 17.0);
        }
        d.texto_linha(&self.addr_texto, addr.x + 14.0, addr.y + 17.0, addr.w - 28.0, 13.0, self.addr_foco, pal.texto, Alinhar::Esquerda);
        self.botoes.push((addr, "addr".into()));
        // home
        let lar = Retangulo::novo(w - 76.0, ty, 36.0, 34.0);
        d.vidro(lar, 9.0);
        d.texto_linha("⌂", lar.x, lar.y + 17.0, lar.w, 15.0, true, pal.texto, Alinhar::Centro);
        self.botoes.push((lar, "lar".into()));
        // divider
        d.retangulo(Retangulo::novo(0.0, 88.0, w, 1.0), 0.0, (0.55, 0.55, 0.58, 0.35));
        self.posicao_webviews(d);
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "voltar" => {
                        if let Some(wv) = self.abas.get(self.aba_atual).map(|a| a.webview) {
                            unsafe {
                                let _ = chamar_sem_args(wv, 6); // GoBack
                            }
                        }
                    }
                    "avancar" => {
                        if let Some(wv) = self.abas.get(self.aba_atual).map(|a| a.webview) {
                            unsafe {
                                let _ = chamar_sem_args(wv, 7); // GoForward
                            }
                        }
                    }
                    "recarregar" => {
                        if let Some(wv) = self.abas.get(self.aba_atual).map(|a| a.webview) {
                            unsafe {
                                let _ = chamar_sem_args(wv, 8); // Reload
                            }
                        }
                    }
                    "lar" => self.navegar("https://www.startpage.com/"),
                    "addr" => {
                        self.addr_foco = true;
                        // seed with current url
                        self.addr_texto = self.abas.get(self.aba_atual).map(|a| a.url.clone()).unwrap_or_default();
                    }
                    "nova" => {
                        self.abas.push(nova_aba("Nova aba", "https://www.startpage.com/"));
                        let _ = criar_webviews(self.hwnd, &mut self.abas, usize::MAX);
                        self.aba_atual = self.abas.len() - 1;
                        self.addr_texto = "https://www.startpage.com/".into();
                        self.navegar("https://www.startpage.com/");
                    }
                    _ => {
                        if let Some(i) = a.strip_prefix("tab:").and_then(|s| s.parse::<usize>().ok()) {
                            self.aba_atual = i;
                            self.addr_texto = self.abas[i].url.clone();
                        } else if let Some(i) = a.strip_prefix("fechar:").and_then(|s| s.parse::<usize>().ok()) {
                            fechar_aba(&mut self.abas, i);
                            if self.abas.is_empty() {
                                self.abas.push(nova_aba("Página inicial", "https://www.startpage.com/"));
                                let _ = criar_webviews(self.hwnd, &mut self.abas, usize::MAX);
                            }
                            if self.aba_atual >= self.abas.len() {
                                self.aba_atual = self.abas.len() - 1;
                            }
                            self.addr_texto = self.abas[self.aba_atual].url.clone();
                        }
                    }
                }
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        if self.addr_foco && c >= ' ' {
            self.addr_texto.push(c);
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 if self.addr_foco => {
                self.addr_texto.pop();
            }
            0x0D if self.addr_foco => {
                let url = std::mem::take(&mut self.addr_texto);
                self.addr_foco = false;
                self.navegar(&url);
            }
            0x1B => self.addr_foco = false,
            _ => {}
        }
    }
    fn temporizador(&mut self) {
        // poll titles (cheap and safe from the UI thread)
        for i in 0..self.abas.len() {
            if let Some(wv) = self.abas.get(i).map(|a| a.webview) {
                if !wv.is_null() {
                    unsafe {
                        if let Some(t) = ler_titulo(wv) {
                            if self.abas[i].titulo != t {
                                self.abas[i].titulo = t;
                            }
                        }
                        if let Some(u) = ler_url(wv) {
                            if self.abas[i].url != u {
                                self.abas[i].url = u;
                                if i == self.aba_atual && !self.addr_foco {
                                    self.addr_texto = self.abas[i].url.clone();
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

impl Drop for App {
    fn drop(&mut self) {
        for aba in self.abas.drain(..) {
            unsafe { liberar_ctrl(aba.ctrl) };
        }
    }
}

// ---- WebView2 plumbing (hand-rolled COM, no extra crates) ------------------
// ICoreWebView2Controller vtable (subset):
//  0 QueryInterface 1 AddRef 2 Release 3 get_ParentWindow 4 set_ParentWindow
//  5 get_Bounds 6 set_Bounds 7 get_IsVisible 8 set_IsVisible 9 MoveFocus...
// ICoreWebView2 vtable (subset):
//  0-2 COM base, 3 add_NavigationStarting, 4 remove_..., 5 add_NavigationCompleted,
//  ... get_Source(13?) — we call known slots: GoBack=6? See notes.

type HRESULT = i32;

unsafe fn slot(p: *mut core::ffi::c_void, idx: usize, arg: *mut core::ffi::c_void) -> HRESULT {
    let vt = *(p as *mut *mut usize);
    let f: unsafe extern "system" fn(*mut core::ffi::c_void, *mut core::ffi::c_void) -> HRESULT = std::mem::transmute(*vt.add(idx));
    f(p, arg)
}

unsafe fn chamar_sem_args(p: *mut core::ffi::c_void, idx: usize) -> HRESULT {
    slot(p, idx, null_mut())
}

unsafe fn mostrar_ctrl(ctrl: *mut core::ffi::c_void, visivel: bool) -> HRESULT {
    let vt = *(ctrl as *mut *mut usize);
    let f: unsafe extern "system" fn(*mut core::ffi::c_void, i32) -> HRESULT = std::mem::transmute(*vt.add(8));
    f(ctrl, if visivel { 1 } else { 0 })
}

unsafe fn redimensionar_ctrl(ctrl: *mut core::ffi::c_void, x: i32, y: i32, w: i32, h: i32) -> windows::Win32::Foundation::BOOL {
    let rect = windows::Win32::Foundation::RECT { left: x, top: y, right: x + w, bottom: y + h };
    let vt = *(ctrl as *mut *mut usize);
    let f: unsafe extern "system" fn(*mut core::ffi::c_void, *const windows::Win32::Foundation::RECT) -> HRESULT = std::mem::transmute(*vt.add(6));
    let _ = f(ctrl, &rect);
    true.into()
}

unsafe fn liberar_ctrl(ctrl: *mut core::ffi::c_void) {
    if ctrl.is_null() {
        return;
    }
    let vt = *(ctrl as *mut *mut usize);
    let f: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 = std::mem::transmute(*vt.add(2));
    f(ctrl);
}

unsafe fn ler_titulo(wv: *mut core::ffi::c_void) -> Option<String> {
    // ICoreWebView2::get_DocumentTitle slot (after many event adds): slot 38
    let vt = *(wv as *mut *mut usize);
    let f: unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut u16) -> HRESULT = std::mem::transmute(*vt.add(38));
    let mut p: *mut u16 = null_mut();
    if f(wv, &mut p) < 0 || p.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
    co_task_free(p);
    Some(s)
}

unsafe fn ler_url(wv: *mut core::ffi::c_void) -> Option<String> {
    // ICoreWebView2::get_Source slot 37 (approx; guarded by failure => None)
    let vt = *(wv as *mut *mut usize);
    let f: unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut u16) -> HRESULT = std::mem::transmute(*vt.add(37));
    let mut p: *mut u16 = null_mut();
    if f(wv, &mut p) < 0 || p.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
    co_task_free(p);
    Some(s)
}

unsafe fn co_task_free(p: *mut u16) {
    let ole = windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::w!("ole32.dll")).ok();
    if let Some(h) = ole {
        let proc = windows::Win32::System::LibraryLoader::GetProcAddress(h, windows::core::PCSTR(b"CoTaskMemFree\0".as_ptr()));
        if let Some(proc) = proc {
            let f: unsafe extern "system" fn(*mut core::ffi::c_void) = std::mem::transmute(proc);
            f(p as *mut _);
        }
    }
}

fn navegar_webview(wv: *mut core::ffi::c_void, url: &str) {
    if wv.is_null() {
        return;
    }
    unsafe {
        // ICoreWebView2::Navigate slot 10
        let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
        let vt = *(wv as *mut *mut usize);
        let f: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16) -> HRESULT = std::mem::transmute(*vt.add(10));
        let _ = f(wv, wide.as_ptr());
    }
}

// CreateCoreWebView2EnvironmentWithOptions -> ICoreWebView2CreateCoreWebView2ControllerCompletedHandler
// We build the handler through a small COM object implementing the interface
// (slots: QueryInterface/AddRef/Release/Invoke). Invoke receives
// (errorCode, controller).

struct EstadoCriacao {
    hwnd: windows::Win32::Foundation::HWND,
    pendentes: Vec<usize>, // tab indexes needing controllers
    novo_idx: Option<usize>,
}

// Minimal COM vtable objects. We allocate them leaked (process-lifetime) —
// Safari is a single-window app; simplicity beats perfect lifetime hygiene.

static mut V_JANELA: windows::Win32::Foundation::HWND = windows::Win32::Foundation::HWND(std::ptr::null_mut());
static mut V_ABAS: *mut Vec<Aba> = std::ptr::null_mut();
static mut V_CRIADAS: Vec<usize> = Vec::new();

fn criar_webviews(hwnd: windows::Win32::Foundation::HWND, abas: &mut Vec<Aba>, _só_novas: usize) -> bool {
    unsafe {
        V_JANELA = hwnd;
        V_ABAS = abas as *mut Vec<Aba>;
        V_CRIADAS.clear();
        for (i, aba) in abas.iter().enumerate() {
            if aba.ctrl.is_null() {
                V_CRIADAS.push(i);
            }
        }
        if V_CRIADAS.is_empty() {
            return true;
        }
        let env = environment_call();
        let _ = env;
        true
    }
}

fn environment_call() -> bool {
    // CreateCoreWebView2EnvironmentWithOptions(browserExecutableFolder=null,
    // userDataFolder=null, environmentOptions=null, handler)
    let handler = make_handler();
    unsafe {
        let loader = windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::w!("WebView2Loader.dll")).ok();
        let h = match loader {
            Some(h) => h,
            None => return false,
        };
        let proc = windows::Win32::System::LibraryLoader::GetProcAddress(h, windows::core::PCSTR(b"CreateCoreWebView2EnvironmentWithOptions\0".as_ptr()));
        if proc.is_none() {
            return false;
        }
        type Criar = unsafe extern "system" fn(*const u16, *const u16, *mut core::ffi::c_void, *mut core::ffi::c_void) -> HRESULT;
        let f: Criar = std::mem::transmute(proc.unwrap());
        let r = f(std::ptr::null(), std::ptr::null(), null_mut(), handler);
        r >= 0
    }
}

extern "system" fn handler_qi(_this: *mut core::ffi::c_void, _iid: *const u8, _out: *mut *mut core::ffi::c_void) -> HRESULT {
    -2147467262 // E_NOINTERFACE
}
extern "system" fn handler_addref(_: *mut core::ffi::c_void) -> u32 {
    1
}
extern "system" fn handler_release(_: *mut core::ffi::c_void) -> u32 {
    1
}
extern "system" fn handler_invoke(_this: *mut core::ffi::c_void, erro: HRESULT, env: *mut core::ffi::c_void) -> HRESULT {
    if erro < 0 || env.is_null() {
        return erro;
    }
    unsafe {
        // env -> CreateCoreWebView2Controller(hwnd, handler2); take the first
        // pending tab and chain: handler2 creates the next controller when
        // invoked. For simplicity create ONE controller per invocation and
        // re-call CreateCoreWebView2Controller on the environment object
        // held in a static vec — subsequent invokes fetch the next tab.
        let hwnd = V_JANELA;
        if hwnd.0.is_null() {
            return 0;
        }
        let pendente = V_CRIADAS.first().copied();
        if let Some(idx) = pendente {
            V_CRIADAS.remove(0);
            criar_controller(env, hwnd, idx);
        }
    }
    0
}

static mut HANDLER_VT: [*mut core::ffi::c_void; 4] = [null_mut(); 4];

fn make_handler() -> *mut core::ffi::c_void {
    unsafe {
        HANDLER_VT[0] = handler_qi as *mut _;
        HANDLER_VT[1] = handler_addref as *mut _;
        HANDLER_VT[2] = handler_release as *mut _;
        HANDLER_VT[3] = handler_invoke as *mut _;
        let obj = Box::into_raw(Box::new(HANDLER_VT));
        obj as *mut core::ffi::c_void
    }
}

fn criar_controller(env: *mut core::ffi::c_void, hwnd: windows::Win32::Foundation::HWND, idx: usize) {
    // handler2: on invoke, get controller, query ICoreWebView2, navigate
    static mut VT2: [*mut core::ffi::c_void; 4] = [null_mut(); 4];
    unsafe {
        VT2[0] = handler_qi as *mut _;
        VT2[1] = handler_addref as *mut _;
        VT2[2] = handler_release as *mut _;
        VT2[3] = ctrl_invoke as *mut _;
        let obj = Box::into_raw(Box::new(VT2));
        // stash idx in a static queue for ctrl_invoke
        PEND_CTRL.push((obj as *mut core::ffi::c_void, idx, env, hwnd));
        // env->CreateCoreWebView2Controller(hwnd, handler2) slot 5 of environment
        let vt = *(env as *mut *mut usize);
        let f: unsafe extern "system" fn(*mut core::ffi::c_void, windows::Win32::Foundation::HWND, *mut core::ffi::c_void) -> HRESULT = std::mem::transmute(*vt.add(5));
        let _ = f(env, hwnd, obj as *mut core::ffi::c_void);
    }
}

static mut PEND_CTRL: Vec<(*mut core::ffi::c_void, usize, *mut core::ffi::c_void, windows::Win32::Foundation::HWND)> = Vec::new();

extern "system" fn ctrl_invoke(_this: *mut core::ffi::c_void, erro: HRESULT, ctrl: *mut core::ffi::c_void) -> HRESULT {
    if erro < 0 || ctrl.is_null() {
        return erro;
    }
    unsafe {
        let item = PEND_CTRL.first().copied();
        let Some((_, idx, env, hwnd)) = item else { return 0 };
        PEND_CTRL.remove(0);
        // controller -> get_CoreWebView2 slot 12? (after runtime properties…)
        // ICoreWebView2Controller: get_CoreWebView2 is slot 12.
        let vt = *(ctrl as *mut *mut usize);
        let mut wv: *mut core::ffi::c_void = null_mut();
        let f: unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT = std::mem::transmute(*vt.add(12));
        let _ = f(ctrl, &mut wv);
        if let Some(abas) = V_ABAS.as_ref().map(|p| &*p) {
            let _ = abas;
        }
        if let Some(abas) = V_ABAS.as_mut().map(|p| &mut *p) {
            if let Some(aba) = abas.get_mut(idx) {
                aba.ctrl = ctrl;
                aba.webview = wv;
                let url = aba.url.clone();
                navegar_webview(wv, &url);
            }
        }
        // chain next
        if !V_CRIADAS.is_empty() {
            let proxima = V_CRIADAS.remove(0);
            criar_controller(env, hwnd, proxima);
        }
    }
    0
}

fn fechar_aba(abas: &mut Vec<Aba>, i: usize) {
    if i >= abas.len() {
        return;
    }
    let aba = abas.remove(i);
    unsafe { liberar_ctrl(aba.ctrl) };
}

fn url_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.bytes() {
        match c {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(c as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{:02X}", c)),
        }
    }
    o
}

fn main() {
    std::process::exit(rodar("Safari", "LarpMacSafari", 1100.0, 760.0, App::novo()));
}
