#![windows_subsystem = "windows"]
//! Terminal — a real console: spawns cmd.exe on pipes, streams its output,
//! echoes input locally and sends lines to the shell's stdin.

use std::io::Read as _;
use std::sync::{Arc, Mutex};

#[link(name = "kernel32")]
extern "system" {
    #[link_name = "CreatePipe"]
    fn CreatePipe_FFI(read: *mut *mut core::ffi::c_void, write: *mut *mut core::ffi::c_void, attrs: *const core::ffi::c_void, size: u32) -> i32;
    #[link_name = "ReadFile"]
    fn ReadFile_FFI(h: *mut core::ffi::c_void, buf: *mut u8, to_read: u32, read: *mut u32, overlapped: *const core::ffi::c_void) -> i32;
    #[link_name = "WriteFile"]
    fn WriteFile_FFI(h: *mut core::ffi::c_void, buf: *const u8, to_write: u32, written: *mut u32, overlapped: *const core::ffi::c_void) -> i32;
    #[link_name = "CreateProcessW"]
    fn CreateProcessW_FFI(app: *const u16, cmd: *mut u16, proc_attrs: *const core::ffi::c_void, thread_attrs: *const core::ffi::c_void, inherit: i32, flags: u32, env: *const core::ffi::c_void, cwd: *const u16, si: *const windows::Win32::System::Threading::STARTUPINFOW, pi: *mut windows::Win32::System::Threading::PROCESS_INFORMATION) -> i32;
}

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

struct App {
    tela: Arc<Mutex<String>>,
    entrada: String,
    stdin: Option<windows::Win32::Foundation::HANDLE>,
    processo: Option<windows::Win32::Foundation::HANDLE>,
    scroll: usize,
}

fn limpar_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // skip CSI sequence or single escape
            if chars.peek() == Some(&'[') {
                chars.next();
                for c2 in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c2) {
                        break;
                    }
                }
            } else {
                let _ = chars.next();
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

impl App {
    fn novo() -> App {
        let tela = Arc::new(Mutex::new(String::from("LarpMac Terminal — cmd.exe\r\nDigite 'sair' para fechar ou use os comandos do Windows.\r\n\r\n")));
        let mut app = App { tela: tela.clone(), entrada: String::new(), stdin: None, processo: None, scroll: 0 };
        app.iniciar();
        app
    }
    fn iniciar(&mut self) {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::{
            ResumeThread, STARTUPINFOW, PROCESS_INFORMATION, CREATE_NO_WINDOW,
        };
        unsafe {
            let mut hleitura: HANDLE = HANDLE::default();
            let mut hescrita: HANDLE = HANDLE::default();
            if CreatePipe_FFI(&mut hleitura.0, &mut hescrita.0, std::ptr::null(), 0) == 0 {
                self.tela.lock().unwrap().push_str("[falha ao criar pipes]\r\n");
                return;
            }
            let mut hleitura_in: HANDLE = HANDLE::default();
            let mut hescrita_in: HANDLE = HANDLE::default();
            if CreatePipe_FFI(&mut hleitura_in.0, &mut hescrita_in.0, std::ptr::null(), 0) == 0 {
                return;
            }
            let mut si = STARTUPINFOW::default();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.dwFlags = windows::Win32::System::Threading::STARTF_USESTDHANDLES;
            si.hStdOutput = hescrita;
            si.hStdError = hescrita;
            si.hStdInput = hleitura_in;
            let comspec = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
            let mut cmdline: Vec<u16> = format!("\"{comspec}\"").encode_utf16().chain([0]).collect();
            let mut pi = PROCESS_INFORMATION::default();
            let cwd: Vec<u16> = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()).encode_utf16().chain([0]).collect();
            let r = CreateProcessW_FFI(
                std::ptr::null(),
                cmdline.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
                (CREATE_NO_WINDOW | windows::Win32::System::Threading::DETACHED_PROCESS).0,
                std::ptr::null(),
                cwd.as_ptr(),
                &si,
                &mut pi,
            );
            let _ = cmdline;
            if r == 0 {
                self.tela.lock().unwrap().push_str("[falha ao iniciar o cmd.exe]\r\n");
                return;
            }
            let _ = ResumeThread(pi.hThread);
            let _ = windows::Win32::Foundation::CloseHandle(pi.hThread);
            let _ = windows::Win32::Foundation::CloseHandle(hescrita);
            let _ = windows::Win32::Foundation::CloseHandle(hleitura_in);
            self.stdin = Some(hescrita_in);
            self.processo = Some(pi.hProcess);
            // reader thread
            let tela2 = self.tela.clone();
            let hraw = hleitura.0 as usize;
            std::thread::spawn(move || {
                let mut h = windows::Win32::Foundation::HANDLE(hraw as *mut core::ffi::c_void);
                loop {
                    let mut buf = [0u8; 4096];
                    let mut lidos: u32 = 0;
                    let ok = unsafe {
                        ReadFile_FFI(h.0, buf.as_mut_ptr(), buf.len() as u32, &mut lidos, std::ptr::null()) != 0 && lidos > 0
                    };
                    if !ok {
                        break;
                    }
                    let txt = limpar_ansi(&String::from_utf8_lossy(&buf[..lidos as usize]));
                    if let Ok(mut t) = tela2.lock() {
                        t.push_str(&txt);
                        if t.len() > 200_000 {
                            let corte = t.len() - 100_000;
                            t.drain(..corte);
                        }
                    }
                    let _ = &mut h;
                }
                if let Ok(mut t) = tela2.lock() {
                    t.push_str("\r\n[sessão encerrada]\r\n");
                }
            });
            let _ = HANDLE::default();
        }
    }
    fn enviar_linha(&mut self, linha: &str) {
        self.tela.lock().unwrap().push_str(&format!("{linha}\r\n"));
        if let Some(h) = self.stdin {
            let texto = format!("{linha}\r\n");
            let mut escritos: u32 = 0;
            unsafe {
                let _ = unsafe { WriteFile_FFI(h.0, texto.as_ptr(), texto.len() as u32, &mut escritos, std::ptr::null()) };
            }
        }
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        let w = d.largura;
        let h = d.altura;
        // terminal dark glass card
        d.retangulo(Retangulo::novo(10.0, 10.0, w - 20.0, h - 20.0), 14.0, (0.11, 0.11, 0.13, 0.92));
        let tela_txt = self.tela.lock().unwrap().clone();
        let prompt = format!("{}>{}", std::env::var("USERPROFILE").unwrap_or_default(), self.entrada);
        let completo = format!("{tela_txt}{prompt}▊");
        let linhas: Vec<&str> = completo.lines().collect();
        let lh = 17.0;
        let visiveis = ((h - 40.0) / lh) as usize;
        let inicio = linhas.len().saturating_sub(visiveis + self.scroll);
        let fim = (linhas.len() - self.scroll).min(inicio + visiveis);
        let mut y = 20.0;
        for linha in linhas.iter().skip(inicio).take(fim - inicio) {
            d.texto_linha(linha, 22.0, y + lh / 2.0, w - 44.0, 13.5, false, (0.85, 0.92, 0.82, 1.0), Alinhar::Esquerda);
            y += lh;
        }
        d.texto_linha("Terminal", 22.0, 14.0, 200.0, 11.0, true, (0.6, 0.65, 0.6, 1.0), Alinhar::Esquerda);
    }
    fn caractere(&mut self, c: char) {
        if c == '\r' || c == '\n' {
            let linha = std::mem::take(&mut self.entrada);
            self.enviar_linha(&linha);
            self.scroll = 0;
            return;
        }
        if c >= ' ' {
            self.entrada.push(c);
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 => {
                self.entrada.pop();
            }
            0x26 => {
                // up: scroll up
                self.scroll = (self.scroll + 3).min(200);
            }
            0x28 => {
                self.scroll = self.scroll.saturating_sub(3);
            }
            _ => {}
        }
    }
    fn temporizador(&mut self) {}
    fn quer_temporizador(&self) -> bool {
        true
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // best effort: close stdin so cmd exits on its own
        if let Some(h) = self.stdin.take() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }
}

fn main() {
    std::process::exit(rodar("Terminal", "LarpMacTerminal", 860.0, 540.0, App::novo()));
}
