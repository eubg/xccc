#![windows_subsystem = "windows"]
//! Calendário — month grid with real reminders from Lembretes' data file.

use std::path::PathBuf;

use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

fn dados_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join(nomes::DATA_SUBDIR);
    let _ = std::fs::create_dir_all(&d);
    d
}

fn dias_no_mes(ano: i32, mes: u32) -> u32 {
    match mes {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

// Sakamoto's algorithm: 0 = Sunday
fn dia_da_semana(ano: i32, mes: u32, dia: u32) -> u32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = ano;
    if mes < 3 {
        y -= 1;
    }
    ((y + y / 4 - y / 100 + y / 400 + t[(mes - 1) as usize] + dia as i32) % 7) as u32
}

struct App {
    ano: i32,
    mes: u32,
    hoje: (i32, u32, u32),
    sel_dia: u32,
    botoes: Vec<(Retangulo, String)>,
    grade: Vec<(Retangulo, u32)>, // cellsrect -> day (0 = padding)
}

impl App {
    fn novo() -> App {
        let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        App {
            ano: st.wYear as i32,
            mes: st.wMonth as u32,
            hoje: (st.wYear as i32, st.wMonth as u32, st.wDay as u32),
            sel_dia: st.wDay as u32,
            botoes: Vec::new(),
            grade: Vec::new(),
        }
    }
    fn lembretes_do_dia(&self) -> Vec<String> {
        let chave = format!("{:04}-{:02}-{:02}", self.ano, self.mes, self.sel_dia);
        let arq = dados_dir().join("lembretes.txt");
        let Ok(t) = std::fs::read_to_string(&arq) else { return Vec::new() };
        t.lines()
            .filter_map(|l| {
                let mut p = l.splitn(3, '|');
                let d = p.next()?;
                let feito = p.next()?;
                let texto = p.next()?;
                if d == chave && feito == "0" {
                    Some(texto.to_string())
                } else {
                    None
                }
            })
            .collect()
    }
    fn ir_mes(&mut self, delta: i32) {
        let mut m = self.mes as i32 + delta;
        let mut a = self.ano;
        while m < 1 {
            m += 12;
            a -= 1;
        }
        while m > 12 {
            m -= 12;
            a += 1;
        }
        self.mes = m as u32;
        self.ano = a;
        self.sel_dia = 1;
    }
}

const MESES: [&str; 12] = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        self.grade.clear();
        let w = d.largura;
        let x0 = 24.0;
        let y0 = 20.0;
        d.texto_linha(&format!("{} {}", MESES[(self.mes - 1) as usize], self.ano), x0, y0 + 16.0, 320.0, 24.0, true, d.paleta.texto, Alinhar::Esquerda);
        let ant = Retangulo::novo(x0 + 340.0, y0, 36.0, 32.0);
        d.vidro(ant, 9.0);
        d.texto_linha("‹", ant.x, ant.y + 16.0, ant.w, 16.0, true, d.paleta.texto, Alinhar::Centro);
        self.botoes.push((ant, "ant".into()));
        let prox = Retangulo::novo(x0 + 384.0, y0, 36.0, 32.0);
        d.vidro(prox, 9.0);
        d.texto_linha("›", prox.x, prox.y + 16.0, prox.w, 16.0, true, d.paleta.texto, Alinhar::Centro);
        self.botoes.push((prox, "prox".into()));

        let dias_sem = ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"];
        let cell = 58.0;
        let gx = x0;
        let gy = y0 + 52.0;
        for (i, rot) in dias_sem.iter().enumerate() {
            d.texto_linha(rot, gx + cell * i as f32, gy + 10.0, cell, 12.0, true, d.paleta.texto_dim, Alinhar::Centro);
        }
        let primeiro = dia_da_semana(self.ano, self.mes, 1);
        let total = dias_no_mes(self.ano, self.mes);
        let idx0 = primeiro as i32;
        for dia in 1..=total {
            let idx = idx0 + dia as i32 - 1;
            let col = (idx % 7) as f32;
            let row = (idx / 7) as f32;
            let r = Retangulo::novo(gx + col * cell + 2.0, gy + 26.0 + row * cell + 2.0, cell - 4.0, cell - 4.0);
            let eh_hoje = self.hoje == (self.ano, self.mes, dia);
            let eh_sel = dia == self.sel_dia;
            if eh_sel {
                d.retangulo(r, 12.0, d.paleta.acento);
            } else if eh_hoje {
                d.vidro(r, 12.0);
            }
            let cor = if eh_sel { (1.0, 1.0, 1.0, 1.0) } else { d.paleta.texto };
            d.texto_linha(&dia.to_string(), r.x, r.y + r.h / 2.0, r.w, 16.0, eh_hoje || eh_sel, cor, Alinhar::Centro);
            self.grade.push((r, dia));
        }
        // side panel
        let px = gx + 7.0 * cell + 24.0;
        let pw = w - px - 20.0;
        d.texto_linha(&format!("{} de {} de {}", self.sel_dia, MESES[(self.mes - 1) as usize], self.ano), px, y0 + 16.0, pw, 17.0, true, d.paleta.texto, Alinhar::Esquerda);
        let mut ly = y0 + 56.0;
        let lembretes = self.lembretes_do_dia();
        if lembretes.is_empty() {
            d.texto_linha("Nenhum lembrete neste dia.", px, ly + 12.0, pw, 13.0, false, d.paleta.texto_dim, Alinhar::Esquerda);
        } else {
            for t in &lembretes {
                d.circulo(px + 8.0, ly + 10.0, 4.0, d.paleta.acento);
                d.texto_linha(t, px + 20.0, ly + 12.0, pw - 24.0, 13.0, false, d.paleta.texto, Alinhar::Esquerda);
                ly += 26.0;
            }
        }
        let bn = Retangulo::novo(px, ly + 16.0, 220.0, 36.0);
        d.vidro(bn, 10.0);
        d.texto_linha("＋ Novo lembrete neste dia", bn.x, bn.y + 18.0, bn.w, 13.0, true, d.paleta.texto, Alinhar::Centro);
        self.botoes.push((bn, "novo".into()));
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                match a.as_str() {
                    "ant" => self.ir_mes(-1),
                    "prox" => self.ir_mes(1),
                    "novo" => {
                        let data = format!("{:04}-{:02}-{:02}", self.ano, self.mes, self.sel_dia);
                        let mut buf = vec![0u16; 1024];
                        let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
                        buf.truncate(n as usize);
                        let pasta = PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                        let exe = pasta.join(nomes::REMINDERS_EXE);
                        let _ = std::process::Command::new(exe).arg(format!("--data={data}")).spawn();
                    }
                    _ => {}
                }
                return;
            }
        }
        for (r, dia) in &self.grade {
            if r.contem(x, y) {
                self.sel_dia = *dia;
                return;
            }
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x25 => self.sel_dia = self.sel_dia.saturating_sub(1).max(1),
            0x27 => self.sel_dia = (self.sel_dia + 1).min(dias_no_mes(self.ano, self.mes)),
            0x26 => self.sel_dia = self.sel_dia.saturating_sub(7).max(1),
            0x28 => self.sel_dia = (self.sel_dia + 7).min(dias_no_mes(self.ano, self.mes)),
            _ => {}
        }
    }
}

fn main() {
    std::process::exit(rodar("Calendário", "LarpMacCalendar", 760.0, 520.0, App::novo()));
}
