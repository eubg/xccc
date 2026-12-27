//! `ajustes.txt` — the shell's settings file: plain `key=value` lines in
//! `%LOCALAPPDATA%\LarpMac\ajustes.txt`, saved whenever a setting changes and
//! re-read by every process (shell timers watch the mtime; injected windows
//! re-read on WM_SETTINGCHANGE). Same idea (and file format) as WacOS's
//! ajustes.txt, original code here.
//!
//! Keys whose old registry value was backed up are stored as `antes_<key>`
//! (`x` = did not exist) so uninstall / "devolver tudo" restores Windows
//! exactly as it was. See `win::registro`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::tema::Tema;

#[derive(Clone, Debug)]
pub struct Ajustes {
    pub tema: Tema,
    pub escuro: bool,
    /// "vidro real": glass backed by a live capture of what is behind the
    /// panel (see win::captura) instead of only the DWM system backdrop.
    pub vidro_real: bool,
    /// Specular rim strength, 0..2 (100% = 1.0). Key: vidro_contorno (percent).
    pub vidro_contorno: f32,
    /// Lens refraction strength of the real-glass edge, 0..1.
    pub refracao: f32,
    pub reduzir_transparencia: bool,
    pub tingido: bool,
    pub dock_magnificar: bool,
    pub dock_autohide: bool,
    pub dock_tamanho: f32,
    pub mostrar_relogio_segundos: bool,
    /// Injected Mac title bars on every app (including Explorer).
    pub titulos_mac: bool,
    /// Hide Windows screens: taskbar, Explorer desktop icons, Game Bar, ...
    pub esconder_telas_windows: bool,
    /// Crash alerts in Mac style ("X fechou inesperadamente.").
    pub crash_mac: bool,
    /// Folders open in LarpMacFinder instead of Explorer (registry ProgId).
    pub finder_padrao: bool,
    /// Replace Explorer as the Winlogon shell (installer opt-in, backed up).
    pub substituir_shell: bool,
    /// Redirect ms-settings: etc. to the LarpMac apps (per-user protocol).
    pub redirecionar_ms_settings: bool,
    /// Pinned Dock apps (exe file names, order matters). Empty = defaults.
    pub dock_pinned: Vec<String>,
    /// Everything else, preserved verbatim (incl. `antes_*` backups).
    pub extra: BTreeMap<String, String>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            tema: Tema::Tahoe,
            escuro: false,
            vidro_real: true,
            vidro_contorno: 1.0,
            refracao: 0.6,
            reduzir_transparencia: false,
            tingido: false,
            dock_magnificar: true,
            dock_autohide: false,
            dock_tamanho: 1.0,
            mostrar_relogio_segundos: false,
            titulos_mac: true,
            esconder_telas_windows: true,
            crash_mac: true,
            finder_padrao: false,
            substituir_shell: false,
            redirecionar_ms_settings: false,
            dock_pinned: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

fn b<'a>(m: &'a BTreeMap<String, String>, k: &str, def: bool) -> bool {
    match m.get(k) {
        Some(v) => v.trim() == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on"),
        None => def,
    }
}
fn f(m: &BTreeMap<String, String>, k: &str, def: f32) -> f32 {
    m.get(k).and_then(|v| v.trim().trim_end_matches('%').parse().ok()).unwrap_or(def)
}

impl Ajustes {
    pub fn parse(texto: &str) -> Ajustes {
        let mut m: BTreeMap<String, String> = BTreeMap::new();
        for linha in texto.lines() {
            let linha = linha.trim();
            if linha.is_empty() || linha.starts_with('#') || linha.starts_with(';') {
                continue;
            }
            if let Some(i) = linha.find('=') {
                m.insert(linha[..i].trim().to_string(), linha[i + 1..].trim().to_string());
            }
        }
        let mut a = Ajustes::default();
        a.tema = Tema::de_chave(m.get("tema").map(|s| s.as_str()).unwrap_or("tahoe"));
        // WacOS-style explicit liquid flag wins over the theme name.
        if m.get("liquid_glass").map(|s| s == "1").unwrap_or(false) && a.tema == Tema::Sequoia {
            a.tema = Tema::Tahoe;
        }
        a.escuro = b(&m, "escuro", false);
        a.vidro_real = b(&m, "vidro_real", true);
        a.vidro_contorno = (f(&m, "vidro_contorno", 100.0) / 100.0).clamp(0.0, 2.0);
        a.refracao = f(&m, "liquid_refracao", 0.6).clamp(0.0, 1.0);
        a.reduzir_transparencia = b(&m, "reduzir_transparencia", false);
        a.tingido = b(&m, "liquid_tingido", false);
        a.dock_magnificar = b(&m, "dock_magnificar", true);
        a.dock_autohide = b(&m, "dock_autohide", false);
        a.dock_tamanho = f(&m, "dock_tamanho", 1.0).clamp(0.5, 1.6);
        a.mostrar_relogio_segundos = b(&m, "relogio_segundos", false);
        a.titulos_mac = b(&m, "titulos_mac", true);
        a.esconder_telas_windows = b(&m, "esconder_telas_windows", true);
        a.crash_mac = b(&m, "crash_mac", true);
        a.finder_padrao = b(&m, "finder_padrao", false);
        a.substituir_shell = b(&m, "substituir_shell", false);
        a.redirecionar_ms_settings = b(&m, "redirecionar_ms_settings", false);
        a.dock_pinned = m.get("dock_pinned").map(|s| s.split(',').filter(|x| !x.trim().is_empty()).map(|x| x.trim().to_string()).collect()).unwrap_or_default();
        // Keep everything that is not a known field (before-values etc.).
        const CONHECIDAS: &[&str] = &[
            "tema", "liquid_glass", "golden_gate", "leopard", "system1", "escuro",
            "vidro_real", "vidro_contorno", "liquid_refracao", "reduzir_transparencia",
            "liquid_tingido", "dock_magnificar", "dock_autohide", "dock_tamanho",
            "relogio_segundos", "titulos_mac", "esconder_telas_windows", "crash_mac",
            "finder_padrao", "substituir_shell", "redirecionar_ms_settings", "dock_pinned",
        ];
        for (k, v) in m {
            if !CONHECIDAS.contains(&k.as_str()) {
                a.extra.insert(k, v);
            }
        }
        a
    }

    pub fn serializar(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("tema={}\n", self.tema.chave()));
        s.push_str(&format!("liquid_glass={}\n", if self.tema.liquido() { 1 } else { 0 }));
        s.push_str(&format!("escuro={}\n", self.escuro as u8));
        s.push_str(&format!("vidro_real={}\n", self.vidro_real as u8));
        s.push_str(&format!("vidro_contorno={}\n", (self.vidro_contorno * 100.0).round() as i32));
        s.push_str(&format!("liquid_refracao={}\n", self.refracao));
        s.push_str(&format!("reduzir_transparencia={}\n", self.reduzir_transparencia as u8));
        s.push_str(&format!("liquid_tingido={}\n", self.tingido as u8));
        s.push_str(&format!("dock_magnificar={}\n", self.dock_magnificar as u8));
        s.push_str(&format!("dock_autohide={}\n", self.dock_autohide as u8));
        s.push_str(&format!("dock_tamanho={}\n", self.dock_tamanho));
        s.push_str(&format!("relogio_segundos={}\n", self.mostrar_relogio_segundos as u8));
        s.push_str(&format!("titulos_mac={}\n", self.titulos_mac as u8));
        s.push_str(&format!("esconder_telas_windows={}\n", self.esconder_telas_windows as u8));
        s.push_str(&format!("crash_mac={}\n", self.crash_mac as u8));
        s.push_str(&format!("finder_padrao={}\n", self.finder_padrao as u8));
        s.push_str(&format!("substituir_shell={}\n", self.substituir_shell as u8));
        s.push_str(&format!("redirecionar_ms_settings={}\n", self.redirecionar_ms_settings as u8));
        s.push_str(&format!("dock_pinned={}\n", self.dock_pinned.join(",")));
        for (k, v) in &self.extra {
            s.push_str(&format!("{k}={v}\n"));
        }
        s
    }

    pub fn liquid_glass(&self) -> bool {
        self.tema.liquido() && !self.reduzir_transparencia
    }

    /// Before-value backup slot used by win::registro (`antes_<id>`).
    pub fn antes(&self, id: &str) -> Option<&str> {
        self.extra.get(&format!("antes_{id}")).map(|s| s.as_str())
    }
    pub fn guardar_antes(&mut self, id: &str, valor: Option<&str>) {
        // "x" marks "did not exist" (same convention as WacOS).
        self.extra.insert(format!("antes_{id}"), valor.unwrap_or("x").to_string());
    }

    pub fn carregar_de(caminho: &Path) -> Ajustes {
        match std::fs::read_to_string(caminho) {
            Ok(t) => Ajustes::parse(&t),
            Err(_) => Ajustes::default(),
        }
    }
    pub fn salvar_em(&self, caminho: &Path) -> io::Result<()> {
        if let Some(pai) = caminho.parent() {
            std::fs::create_dir_all(pai)?;
        }
        std::fs::write(caminho, self.serializar())
    }

    /// %LOCALAPPDATA%\LarpMac\ajustes.txt on Windows; ./ajustes.txt elsewhere
    /// (the pure tests drive carregar_de/salvar_em with temp paths directly).
    pub fn caminho_padrao() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(base) = std::env::var("LOCALAPPDATA") {
                return PathBuf::from(base).join(crate::nomes::DATA_SUBDIR).join(crate::nomes::SETTINGS_FILE);
            }
        }
        PathBuf::from(crate::nomes::SETTINGS_FILE)
    }
    pub fn carregar() -> Ajustes {
        Ajustes::carregar_de(&Self::caminho_padrao())
    }
    pub fn salvar(&self) -> io::Result<()> {
        self.salvar_em(&Self::caminho_padrao())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn roundtrip_e_conserva_desconhecidas() {
        let mut a = Ajustes::default();
        a.tema = Tema::GoldenGate;
        a.vidro_contorno = 1.5;
        a.guardar_antes("taskbar_da", None);
        a.extra.insert("dock_lista".into(), "finder;ajustes".into());
        let t = a.serializar();
        let b = Ajustes::parse(&t);
        assert_eq!(b.tema, Tema::GoldenGate);
        assert!((b.vidro_contorno - 1.5).abs() < 1e-6);
        assert_eq!(b.antes("taskbar_da"), Some("x"));
        assert_eq!(b.extra.get("dock_lista").unwrap(), "finder;ajustes");
    }
    #[test]
    fn parse_tolerante() {
        let a = Ajustes::parse("# comentario\ntema = tahoe\nvidro_contorno=150%\nlixo sem igual\n\nescuro=1\n");
        assert_eq!(a.tema, Tema::Tahoe);
        assert!((a.vidro_contorno - 1.5).abs() < 1e-6);
        assert!(a.escuro);
    }
}
