#![windows_subsystem = "windows"]
//! Captura de Tela — grabs the real screen (comum captura), lets you drag a
//! region over the preview, then saves a BMP or copies a DIB to the clipboard.

use std::path::PathBuf;

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::captura;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

struct App {
    imagem: Option<(i32, i32, Vec<u8>)>, // w,h,BGRA top-down
    selecao: Option<(f32, f32, f32, f32)>, // DIP content coords start,end
    arrastando: Option<(f32, f32)>,
    destino: Retangulo, // where the image is drawn (DIP)
    botoes: Vec<(Retangulo, String)>,
    mensagem: String,
}

impl App {
    fn novo() -> App {
        let (sw, sh) = tela_px();
        let img = captura::capturar_pixels(0, 0, sw, sh);
        App { imagem: img, selecao: None, arrastando: None, destino: Retangulo::novo(0.0, 0.0, 1.0, 1.0), botoes: Vec::new(), mensagem: String::new() }
    }
    fn salvar(&mut self, regiao: Option<(i32, i32, i32, i32)>) {
        let pasta = std::env::var("USERPROFILE").map(|u| PathBuf::from(u).join("Pictures").join("Screenshots")).unwrap_or_else(|_| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&pasta);
        let nome = format!("captura-{}.bmp", instante());
        let destino = pasta.join(&nome);
        let (x, y, w, h) = regiao.unwrap_or((0, 0, tela_px().0, tela_px().1));
        if captura::salvar_tela_bmp(&destino, x, y, w, h) {
            self.mensagem = format!("Salvo em {}", destino.display());
        } else {
            self.mensagem = "Falha ao salvar.".into();
        }
    }
    fn copiar_regiao(&self, regiao: (i32, i32, i32, i32)) {
        let (x, y, w, h) = regiao;
        let Some((_, _, pixels)) = captura::capturar_pixels(x, y, w, h) else { return };
        copiar_dib(w, h, &pixels);
    }
    fn rect_tela(&self) -> Option<(i32, i32, i32, i32)> {
        let (sx, sy, ex, ey) = self.selecao?;
        let &(iw, ih, _) = self.imagem.as_ref()?;
        if self.destino.w <= 0.0 || self.destino.h <= 0.0 {
            return None;
        }
        let mx0 = sx.min(ex);
        let my0 = sy.min(ey);
        let mx1 = sx.max(ex);
        let my1 = sy.max(ey);
        let tx0 = ((mx0 - self.destino.x) / self.destino.w * iw as f32) as i32;
        let ty0 = ((my0 - self.destino.y) / self.destino.h * ih as f32) as i32;
        let tx1 = ((mx1 - self.destino.x) / self.destino.w * iw as f32) as i32;
        let ty1 = ((my1 - self.destino.y) / self.destino.h * ih as f32) as i32;
        let x0 = tx0.clamp(0, iw);
        let y0 = ty0.clamp(0, ih);
        let x1 = tx1.clamp(0, iw);
        let y1 = ty1.clamp(0, ih);
        if x1 - x0 < 4 || y1 - y0 < 4 {
            return None;
        }
        Some((x0, y0, x1 - x0, y1 - y0))
    }
}

fn tela_px() -> (i32, i32) {
    (
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) },
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN) },
    )
}

fn instante() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond)
}

fn copiar_dib(largura: i32, altura: i32, pixels_bgra_topdown: &[u8]) {
    unsafe {
        use windows::Win32::Graphics::Gdi::*;
        if windows::Win32::System::DataExchange::OpenClipboard(None).is_err() {
            return;
        }
        let _ = windows::Win32::System::DataExchange::EmptyClipboard();
        // CF_DIB: BITMAPINFOHEADER (positive height = bottom-up) + pixels flipped
        let cab = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        let total = cab + (largura * altura * 4) as u32;
        if let Ok(h) = windows::Win32::System::Memory::GlobalAlloc(windows::Win32::System::Memory::GMEM_MOVEABLE, total as usize) {
            let p = windows::Win32::System::Memory::GlobalLock(h);
            if !p.is_null() {
                let bi = BITMAPINFOHEADER {
                    biSize: cab,
                    biWidth: largura,
                    biHeight: altura, // bottom-up
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0,
                    ..Default::default()
                };
                std::ptr::copy_nonoverlapping(&bi as *const BITMAPINFOHEADER as *const u8, p as *mut u8, cab as usize);
                let dst = (p as *mut u8).add(cab as usize);
                let linha = (largura * 4) as usize;
                for y in 0..altura as usize {
                    let src = altura as usize - 1 - y;
                    std::ptr::copy_nonoverlapping(pixels_bgra_topdown.as_ptr().add(src * linha), dst.add(y * linha), linha);
                }
                let _ = windows::Win32::System::Memory::GlobalUnlock(h);
                let _ = windows::Win32::System::DataExchange::SetClipboardData(8 /* CF_DIB */, windows::Win32::Foundation::HANDLE(h.0));
            }
        }
        let _ = windows::Win32::System::DataExchange::CloseClipboard();
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        let margem = 16.0;
        let barra_h = 52.0;
        let area = Retangulo::novo(margem, 12.0, w - 2.0 * margem, h - barra_h - 24.0);
        if let Some((iw, ih, pixels)) = &self.imagem {
            if let Some(bmp) = larpmac_comum::win::imagem::bitmap_de_pixels(&*d.rt, *iw as u32, *ih as u32, pixels) {
                let escala = ((area.w) / (*iw as f32)).min((area.h) / (*ih as f32));
                let dw = *iw as f32 * escala;
                let dh = *ih as f32 * escala;
                let dest = Retangulo::novo(area.x + (area.w - dw) / 2.0, area.y + (area.h - dh) / 2.0, dw, dh);
                self.destino = dest;
                unsafe {
                    let _ = d.rt.DrawBitmap(&bmp, Some(&larpmac_comum::win::desenho::rect_d2d(dest)), 0.95, larpmac_comum::win::desenho::interp_linear(), None);
                }
            }
        }
        // selection
        if let Some((sx, sy, ex, ey)) = self.selecao {
            let r = Retangulo::novo(sx.min(ex), sy.min(ey), (sx - ex).abs(), (sy - ey).abs());
            d.retangulo(r, 0.0, (0.05, 0.42, 0.95, 0.25));
            unsafe {
                if let Ok(br) = larpmac_comum::win::desenho::pincel_solido(d.rt, &larpmac_comum::win::desenho::cor((0.05, 0.42, 0.95, 1.0))) {
                    let _ = d.rt.DrawRectangle(&larpmac_comum::win::desenho::rect_d2d(r), &br, 2.0, None);
                }
            }
        }
        let by = h - barra_h;
        let mut bx = 16.0;
        for (rot, acao, destaque) in [
            ("Salvar tela cheia", "cheia", false),
            ("Salvar seleção", "selecao", true),
            ("Copiar seleção", "copiar", false),
            ("Recapturar", "denovo", false),
        ] {
            let bw = if rot.len() > 12 { 170.0 } else { 150.0 };
            let r = Retangulo::novo(bx, by, bw, 40.0);
            if destaque {
                d.retangulo(r, 11.0, pal.acento);
                d.texto_linha(rot, r.x, r.y + 20.0, r.w, 13.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
            } else {
                d.vidro(r, 11.0);
                d.texto_linha(rot, r.x, r.y + 20.0, r.w, 13.0, true, pal.texto, Alinhar::Centro);
            }
            self.botoes.push((r, acao.into()));
            bx += bw + 10.0;
        }
        if !self.mensagem.is_empty() {
            d.texto_linha(&self.mensagem, bx + 8.0, by + 20.0, w - bx - 24.0, 12.0, false, pal.acento, Alinhar::Esquerda);
        } else {
            d.texto_linha("Arraste sobre a imagem para selecionar uma região.", bx + 8.0, by + 20.0, w - bx - 24.0, 12.0, false, pal.texto_dim, Alinhar::Esquerda);
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "cheia" => self.salvar(None),
                    "selecao" => {
                        if let Some(reg) = self.rect_tela() {
                            self.salvar(Some(reg));
                        } else {
                            self.mensagem = "Selecione uma região primeiro.".into();
                        }
                    }
                    "copiar" => {
                        if let Some(reg) = self.rect_tela() {
                            self.copiar_regiao(reg);
                            self.mensagem = "Cópia para a área de transferência.".into();
                        }
                    }
                    "denovo" => {
                        let (sw, sh) = tela_px();
                        self.imagem = captura::capturar_pixels(0, 0, sw, sh);
                        self.selecao = None;
                        self.mensagem.clear();
                    }
                    _ => {}
                }
                return;
            }
        }
        if self.destino.contem(x, y) {
            self.arrastando = Some((x, y));
            self.selecao = Some((x, y, x, y));
        }
    }
    fn mover(&mut self, x: f32, y: f32) {
        if let Some((sx, sy)) = self.arrastando {
            self.selecao = Some((sx, sy, x, y));
        }
    }
    fn temporizador(&mut self) {
        unsafe {
            let down = windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x01) as u16 & 0x8000 != 0;
            if !down && self.arrastando.is_some() {
                self.arrastando = None;
                // clamp selection inside the image
                if let Some((sx, sy, ex, ey)) = self.selecao {
                    let d = self.destino;
                    let cx = |v: f32| v.clamp(d.x, d.x + d.w);
                    let cy = |v: f32| v.clamp(d.y, d.y + d.h);
                    self.selecao = Some((cx(sx), cy(sy), cx(ex), cy(ey)));
                }
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn main() {
    std::process::exit(rodar("Captura de Tela", "LarpMacScreenshot", 980.0, 640.0, App::novo()));
}
