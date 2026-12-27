#![windows_subsystem = "windows"]
//! Monitor de Atividade — live process list with CPU sampling and memory.

use std::collections::HashMap;
use std::time::Instant;

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};
use larpmac_comum::win::processos;

#[derive(Clone)]
struct Linha {
    pid: u32,
    nome: String,
    cpu: f64,
    mem_mb: f64,
}

struct App {
    linhas: Vec<Linha>,
    anterior: HashMap<u32, (u64, u64)>, // pid -> (kernel+user 100ns, tickcount64)
    sel: Option<u32>,
    botoes: Vec<(Retangulo, String)>,
    ultima_leitura: Instant,
    busca: String,
}

impl App {
    fn novo() -> App {
        let mut a = App { linhas: Vec::new(), anterior: HashMap::new(), sel: None, botoes: Vec::new(), ultima_leitura: Instant::now(), busca: String::new() };
        a.amostrar();
        a
    }
    fn tempos(pid: u32) -> Option<u64> {
        unsafe {
            use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, windows::Win32::Foundation::BOOL(0), pid).ok()?;
            let mut criado = windows::Win32::Foundation::FILETIME::default();
            let mut sair = windows::Win32::Foundation::FILETIME::default();
            let mut kernel = windows::Win32::Foundation::FILETIME::default();
            let mut user = windows::Win32::Foundation::FILETIME::default();
            let r = GetProcessTimes(h, &mut criado, &mut sair, &mut kernel, &mut user);
            let _ = windows::Win32::Foundation::CloseHandle(h);
            if r.is_err() {
                return None;
            }
            let comb = |f: &windows::Win32::Foundation::FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
            Some(comb(&kernel) + comb(&user))
        }
    }
    fn memoria_mb(pid: u32) -> f64 {
        unsafe {
            use windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS;
            use windows::Win32::System::ProcessStatus::GetProcessMemoryInfo;
            use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
            let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, windows::Win32::Foundation::BOOL(0), pid) else { return 0.0 };
            let mut pmc = PROCESS_MEMORY_COUNTERS::default();
            pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let r = GetProcessMemoryInfo(h, &mut pmc, pmc.cb);
            let _ = windows::Win32::Foundation::CloseHandle(h);
            if r.is_err() {
                0.0
            } else {
                (pmc.WorkingSetSize as f64) / (1024.0 * 1024.0)
            }
        }
    }
    fn amostrar(&mut self) {
        let agora_tick = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        let mut novas: HashMap<u32, (u64, u64)> = HashMap::new();
        let mut linhas: Vec<Linha> = Vec::new();
        let procs = processos::processos();
        for p in &procs {
            let nome = p.nome.clone();
            if !self.busca.is_empty() && !nome.to_lowercase().contains(&self.busca.to_lowercase()) {
                continue;
            }
            let cpu = Self::tempos(p.pid).map(|t| {
                novas.insert(p.pid, (t, agora_tick));
                match self.anterior.get(&p.pid) {
                    Some((t0, tick0)) => {
                        let dt_cpu = t.saturating_sub(*t0) as f64 / 10_000_000.0; // seconds
                        let dt_wall = (agora_tick.saturating_sub(*tick0)) as f64 / 1000.0;
                        if dt_wall > 0.0 {
                            (dt_cpu / dt_wall * 100.0).min(999.0)
                        } else {
                            0.0
                        }
                    }
                    None => 0.0,
                }
            });
            let (cpu_pct, t) = match cpu {
                Some(c) => {
                    let t = novas.get(&p.pid).map(|x| x.0).unwrap_or(0);
                    (c, t)
                }
                None => continue,
            };
            let _ = t;
            linhas.push(Linha { pid: p.pid, nome, cpu: cpu_pct, mem_mb: Self::memoria_mb(p.pid) });
        }
        self.anterior = novas;
        linhas.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));
        self.linhas = linhas;
        self.ultima_leitura = Instant::now();
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        let h = d.altura;
        let pal = d.paleta;
        d.texto_linha("Monitor de Atividade", 18.0, 26.0, 400.0, 19.0, true, pal.texto, Alinhar::Esquerda);
        let forcar = Retangulo::novo(w - 170.0, 12.0, 150.0, 34.0);
        let tem_sel = self.sel.map(|pid| self.linhas.iter().any(|l| l.pid == pid)).unwrap_or(false);
        if tem_sel {
            d.vidro(forcar, 10.0);
        }
        d.texto_linha("Forçar Saída", forcar.x, forcar.y + 17.0, forcar.w, 13.0, true, if tem_sel { (0.92, 0.30, 0.25, 1.0) } else { pal.texto_dim }, Alinhar::Centro);
        self.botoes.push((forcar, "forcar".into()));
        // header
        let hy = 58.0;
        for (rot, x, ww) in [("Processo", 18.0, w * 0.42), ("PID", 18.0 + w * 0.42, 80.0), ("% CPU", 18.0 + w * 0.42 + 80.0, 90.0), ("Memória", 18.0 + w * 0.42 + 170.0, 140.0)] {
            d.texto_linha(rot, x, hy + 10.0, ww, 11.5, true, pal.texto_dim, Alinhar::Esquerda);
        }
        let mut y = hy + 28.0;
        let row_h = 26.0;
        for linha in self.linhas.iter() {
            if y > h - 40.0 {
                break;
            }
            let r = Retangulo::novo(12.0, y, w - 24.0, row_h - 2.0);
            if self.sel == Some(linha.pid) {
                d.vidro(r, 7.0);
            }
            d.texto_linha(&linha.nome, r.x + 6.0, y + row_h / 2.0, w * 0.42, 12.5, self.sel == Some(linha.pid), pal.texto, Alinhar::Esquerda);
            d.texto_linha(&linha.pid.to_string(), r.x + 6.0 + w * 0.42, y + row_h / 2.0, 80.0, 12.0, false, pal.texto_dim, Alinhar::Esquerda);
            let cor_cpu = if linha.cpu > 25.0 { (0.92, 0.30, 0.25, 1.0) } else { pal.texto };
            d.texto_linha(&format!("{:.1}", linha.cpu), r.x + 6.0 + w * 0.42 + 80.0, y + row_h / 2.0, 90.0, 12.0, linha.cpu > 1.0, cor_cpu, Alinhar::Esquerda);
            d.texto_linha(&format!("{:.0} MB", linha.mem_mb), r.x + 6.0 + w * 0.42 + 170.0, y + row_h / 2.0, 140.0, 12.0, false, pal.texto_dim, Alinhar::Esquerda);
            self.botoes.push((r, format!("pid:{}", linha.pid)));
            y += row_h;
        }
        d.texto_linha(&format!("{} processos • atualizado há {}s", self.linhas.len(), self.ultima_leitura.elapsed().as_secs()), 18.0, h - 14.0, 500.0, 11.0, false, pal.texto_dim, Alinhar::Esquerda);
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, a) in self.botoes.clone() {
            if r.contem(x, y) {
                if a == "forcar" {
                    if let Some(pid) = self.sel {
                        let meu = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
                        if pid != meu && pid > 4 {
                            let _ = processos::encerrar_pid(pid);
                            self.sel = None;
                            self.amostrar();
                        }
                    }
                } else if let Some(pid) = a.strip_prefix("pid:").and_then(|s| s.parse::<u32>().ok()) {
                    self.sel = Some(pid);
                }
                return;
            }
        }
    }
    fn temporizador(&mut self) {
        self.amostrar();
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

fn main() {
    std::process::exit(rodar("Monitor de Atividade", "LarpMacActivityMonitor", 780.0, 560.0, App::novo()));
}
