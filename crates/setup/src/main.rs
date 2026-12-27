#![windows_subsystem = "windows"]
//! LarpMacSetup — per-user installer / updater / uninstaller.
//!
//! Modes (like the WacOS setup): Completo (shell + apps + title bars),
//! Só aplicativos, Só barras de título, Aplicativos + barras. Copies the
//! binaries next to this setup into %LOCALAPPDATA%\Programs\LarpMac,
//! writes modo.txt, applies the registry marks (all reversible, backups in
//! ajustes.txt), creates Desktop/Start-Menu shortcuts and — in Completo
//! mode — launches the shell. `--desinstalar` restores Windows exactly and
//! removes the installation; `--instalar` runs silently.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use larpmac_comum::ajustes::Ajustes;
use larpmac_comum::nomes;
use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};
use larpmac_comum::win::registro;

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Completo,
    SoApps,
    SoTitulos,
    AppsTitulos,
}
impl Modo {
    fn chave(&self) -> &'static str {
        match self {
            Modo::Completo => "completo",
            Modo::SoApps => "apps",
            Modo::SoTitulos => "titulos",
            Modo::AppsTitulos => "apps_titulos",
        }
    }
    fn rotulo(&self) -> &'static str {
        match self {
            Modo::Completo => "Completo",
            Modo::SoApps => "Só aplicativos",
            Modo::SoTitulos => "Só barras de título",
            Modo::AppsTitulos => "Aplicativos + barras",
        }
    }
    fn tem_shell(&self) -> bool {
        matches!(self, Modo::Completo)
    }
    fn tem_titulos(&self) -> bool {
        matches!(self, Modo::Completo | Modo::SoTitulos | Modo::AppsTitulos)
    }
    fn tem_apps(&self) -> bool {
        matches!(self, Modo::Completo | Modo::SoApps | Modo::AppsTitulos)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Acao {
    Modo(Modo),
    OptFinder,
    OptShellWinlogon,
    OptMsSettings,
    Instalar,
    Concluir,
    Cancelar,
}

// Layout constants shared by painting and hit-testing.
const LADO: f32 = 28.0;
const Y_INICIO: f32 = 104.0;
const MODO_PASSO: f32 = 60.0;
const MODO_H: f32 = 52.0;
const CHECK_Y0: f32 = 348.0;
const CHECK_PASSO: f32 = 32.0;
const CHECK_H: f32 = 28.0;
const LOG_Y: f32 = 454.0;
const LOG_H: f32 = 100.0;
const BTN_Y: f32 = 570.0;
const BTN_H: f32 = 38.0;

struct App {
    modo: Modo,
    opt_finder: bool,
    opt_shell: bool,
    opt_ms: bool,
    log: Vec<String>,
    instalando: bool,
    feito: bool,
    erro: bool,
    rx: Option<Receiver<String>>,
    largura: f32,
}

impl App {
    fn novo() -> App {
        App {
            modo: Modo::Completo,
            opt_finder: true,
            opt_shell: false,
            opt_ms: true,
            log: Vec::new(),
            instalando: false,
            feito: false,
            erro: false,
            rx: None,
            largura: 720.0,
        }
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.largura = d.largura;
        let w = d.largura;
        let x = LADO;
        let cw = (w - 2.0 * LADO).max(200.0);
        d.texto_linha("Instalar o LarpMac", x, 36.0, cw, 22.0, true, d.paleta.texto, Alinhar::Esquerda);
        d.texto_linha("Escolha o que instalar. Tudo fica na sua conta de usuário — sem serviços, sem drivers, sem administrador.", x, 76.0, cw, 12.5, false, d.paleta.texto_dim, Alinhar::Esquerda);
        for (r, a) in self.retangulos(w) {
            match a {
                Acao::Modo(m) => {
                    let ativo = self.modo == m;
                    if ativo {
                        d.vidro(r, 14.0);
                    }
                    d.circulo(r.x + 22.0, r.y + 26.0, 8.0, if ativo { d.paleta.acento } else { d.paleta.texto_dim });
                    if ativo {
                        d.circulo(r.x + 22.0, r.y + 26.0, 3.5, (1.0, 1.0, 1.0, 1.0));
                    }
                    d.texto_linha(m.rotulo(), r.x + 44.0, r.y + 20.0, r.w - 60.0, 15.0, ativo, d.paleta.texto, Alinhar::Esquerda);
                    d.texto_linha(desc_modo(m), r.x + 44.0, r.y + 38.0, r.w - 60.0, 11.5, false, d.paleta.texto_dim, Alinhar::Esquerda);
                }
                Acao::OptFinder | Acao::OptMsSettings | Acao::OptShellWinlogon => {
                    let (rotulo, ativo) = match a {
                        Acao::OptFinder => ("Finder como o explorador padrão", self.opt_finder),
                        Acao::OptMsSettings => ("Redirecionar os Ajustes do Windows para o LarpMac", self.opt_ms),
                        _ => ("Substituir o Explorer como shell de logon (avançado, reversível)", self.opt_shell),
                    };
                    d.retangulo(Retangulo::novo(r.x + 2.0, r.y + 4.0, 20.0, 20.0), 6.0, if ativo { d.paleta.acento } else { (0.55, 0.55, 0.58, 0.9) });
                    if ativo {
                        d.texto_linha("✓", r.x + 2.0, r.y + 14.0, 20.0, 13.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
                    }
                    d.texto_linha(rotulo, r.x + 32.0, r.y + 14.0, r.w - 40.0, 13.0, ativo, d.paleta.texto, Alinhar::Esquerda);
                }
                Acao::Instalar => {
                    d.retangulo(r, 11.0, d.paleta.acento);
                    d.texto_linha("Instalar o LarpMac", r.x, r.y + 19.0, r.w, 14.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
                }
                Acao::Concluir => {
                    d.retangulo(r, 11.0, d.paleta.acento);
                    d.texto_linha("Concluir", r.x, r.y + 19.0, r.w, 14.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
                }
                Acao::Cancelar => {
                    d.vidro(r, 11.0);
                    d.texto_linha("Cancelar", r.x, r.y + 19.0, r.w, 14.0, true, d.paleta.texto, Alinhar::Centro);
                }
            }
        }
        if self.instalando {
            d.texto_linha("Instalando…", x, BTN_Y + 19.0, 200.0, 13.0, false, d.paleta.texto_dim, Alinhar::Esquerda);
        }
        let caixa_log = Retangulo::novo(x, LOG_Y, cw, LOG_H);
        d.vidro(caixa_log, 12.0);
        let mut ly = caixa_log.y + 16.0;
        for linha in self.log.iter().rev().take(4).rev() {
            d.texto(linha, Retangulo::novo(caixa_log.x + 14.0, ly, caixa_log.w - 28.0, 18.0), 12.0, false, d.paleta.texto, Alinhar::Esquerda);
            ly += 18.0;
        }
        let _ = self.erro;
    }
    fn clique(&mut self, x: f32, y: f32) {
        if self.instalando {
            return;
        }
        for (r, a) in self.retangulos(self.largura) {
            if r.contem(x, y) {
                match a {
                    Acao::Modo(m) => self.modo = m,
                    Acao::OptFinder => self.opt_finder = !self.opt_finder,
                    Acao::OptShellWinlogon => self.opt_shell = !self.opt_shell,
                    Acao::OptMsSettings => self.opt_ms = !self.opt_ms,
                    Acao::Cancelar => {
                        std::process::exit(0);
                    }
                    Acao::Concluir => {
                        if self.modo.tem_shell() {
                            let shell = destino_instalacao().join(nomes::SHELL_EXE);
                            let _ = std::process::Command::new(shell).spawn();
                        }
                        std::process::exit(0);
                    }
                    Acao::Instalar => self.comecar_instalacao(),
                }
                return;
            }
        }
    }
    fn tecla(&mut self, vk: u32) {
        // Enter = primary button (Instalar / Concluir) as a keyboard fallback.
        if vk == 0x0D && !self.instalando {
            if self.feito {
                if self.modo.tem_shell() {
                    let shell = destino_instalacao().join(nomes::SHELL_EXE);
                    let _ = std::process::Command::new(shell).spawn();
                }
                std::process::exit(0);
            } else {
                self.comecar_instalacao();
            }
        }
    }
    fn temporizador(&mut self) {
        if let Some(rx) = self.rx.take() {
            let mut terminou = false;
            loop {
                match rx.try_recv() {
                    Ok(linha) => {
                        if linha == "\u{1}FIM-OK" {
                            self.feito = true;
                            self.instalando = false;
                            terminou = true;
                        } else if linha == "\u{1}FIM-ERRO" {
                            self.erro = true;
                            self.instalando = false;
                            terminou = true;
                        } else {
                            self.log.push(linha);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.instalando = false;
                        terminou = true;
                        break;
                    }
                }
            }
            if !terminou {
                self.rx = Some(rx);
            }
        }
    }
    fn quer_temporizador(&self) -> bool {
        true
    }
}

impl App {
    /// The one and only layout: every clickable rect, computed from the
    /// window width. Painting and clicking both use this, so a click can
    /// never miss because a hit list was empty or stale.
    fn retangulos(&self, largura: f32) -> Vec<(Retangulo, Acao)> {
        let x = LADO;
        let cw = (largura - 2.0 * LADO).max(200.0);
        let mut v: Vec<(Retangulo, Acao)> = Vec::new();
        for (i, m) in [Modo::Completo, Modo::SoApps, Modo::SoTitulos, Modo::AppsTitulos].iter().enumerate() {
            let y = Y_INICIO + i as f32 * MODO_PASSO;
            v.push((Retangulo::novo(x, y, cw, MODO_H), Acao::Modo(*m)));
        }
        for (i, a) in [Acao::OptFinder, Acao::OptMsSettings, Acao::OptShellWinlogon].iter().enumerate() {
            let y = CHECK_Y0 + i as f32 * CHECK_PASSO;
            v.push((Retangulo::novo(x, y, cw, CHECK_H), *a));
        }
        if self.feito {
            v.push((Retangulo::novo(x + cw - 160.0, BTN_Y, 160.0, BTN_H), Acao::Concluir));
        } else if !self.instalando {
            v.push((Retangulo::novo(x, BTN_Y, 120.0, BTN_H), Acao::Cancelar));
            v.push((Retangulo::novo(x + cw - 190.0, BTN_Y, 190.0, BTN_H), Acao::Instalar));
        }
        v
    }
    fn comecar_instalacao(&mut self) {
        let (tx, rx): (Sender<String>, Receiver<String>) = channel();
        self.rx = Some(rx);
        self.instalando = true;
        self.feito = false;
        self.log.clear();
        let modo = self.modo;
        let finder = self.opt_finder;
        let shellw = self.opt_shell;
        let ms = self.opt_ms;
        std::thread::spawn(move || {
            let txc = tx.clone();
            let ok = instalar(modo, finder, shellw, ms, &mut move |s: String| {
                let _ = txc.send(s);
            });
            let _ = tx.send(if ok { "\u{1}FIM-OK".into() } else { "\u{1}FIM-ERRO".into() });
        });
    }
}

fn desc_modo(m: Modo) -> &'static str {
    match m {
        Modo::Completo => "Shell completo: barra de menus, Dock, Finder, Liquid Glass e apps",
        Modo::SoApps => "Só os 18 aplicativos do LarpMac (nada muda no Windows)",
        Modo::SoTitulos => "Só as barras de título do macOS em todos os apps",
        Modo::AppsTitulos => "Aplicativos + barras de título, sem o shell",
    }
}

fn dir_do_exe() -> PathBuf {
    if let Ok(v) = std::env::var("LARPMAC_ORIGEM") {
        return PathBuf::from(v);
    }
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    buf.truncate(n as usize);
    PathBuf::from(String::from_utf16_lossy(&buf)).parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

fn destino_instalacao() -> PathBuf {
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(v).join(nomes::INSTALL_SUBDIR);
    }
    PathBuf::from("LarpMac")
}

fn dir_dados() -> PathBuf {
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(v).join(nomes::DATA_SUBDIR);
    }
    PathBuf::from(".larpmac")
}

/// The real installer. [log] receives human-readable progress lines.
pub fn instalar<F: FnMut(String)>(modo: Modo, finder_padrao: bool, substituir_shell: bool, redirecionar_ms: bool, log: &mut F) -> bool {
    let origem = dir_do_exe();
    let destino = destino_instalacao();
    log(format!("Origem: {}", origem.display()));
    log(format!("Destino: {}", destino.display()));
    if std::fs::create_dir_all(&destino).is_err() {
        log("ERRO: não foi possível criar a pasta de destino.".into());
        return false;
    }
    // close a running shell from a previous install so files can be replaced
    encerrar("LarpMacShell.exe");
    let mut copiados = 0;
    let mut ok = true;
    let lista = arquivos_do_modo(&origem, modo);
    for arq in &lista {
        let nome = arq.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match std::fs::copy(arq, destino.join(&nome)) {
            Ok(_) => {
                copiados += 1;
                log(format!("  {nome}"));
            }
            Err(e) => {
                ok = false;
                log(format!("ERRO ao copiar {nome}: {e}"));
            }
        }
    }
    log(format!("{copiados} arquivos instalados."));
    // assets (icons/sounds if present)
    for sub in ["icones", "sons", "papeis"] {
        let o = origem.join(sub);
        if o.is_dir() {
            let d = destino.join(sub);
            let _ = copiar_pasta(&o, &d);
        }
    }
    let _ = std::fs::write(destino.join("modo.txt"), modo.chave());
    // settings + registry
    let _ = std::fs::create_dir_all(dir_dados());
    let mut aj = Ajustes::carregar();
    aj.finder_padrao = finder_padrao && modo.tem_apps();
    aj.substituir_shell = substituir_shell && modo.tem_shell();
    aj.redirecionar_ms_settings = redirecionar_ms;
    aj.titulos_mac = modo.tem_titulos();
    let esc = aj.esconder_telas_windows && modo.tem_shell();
    let crash = aj.crash_mac;
    let _ = registro::aplicar(&mut aj, &registro::lista_esconder(), esc);
    let _ = registro::aplicar(&mut aj, &registro::lista_crash(), crash);
    if aj.finder_padrao {
        registro::instalar_finder_padrao(&destino.join(nomes::FINDER_EXE), &dir_dados());
    }
    if aj.redirecionar_ms_settings {
        registro::definir_ms_settings(&destino.join(nomes::SETTINGS_EXE));
    }
    if aj.substituir_shell {
        registro::definir_shell_winlogon(&mut aj, &destino.join(nomes::SHELL_EXE));
    }
    let _ = aj.salvar();
    registro::avisar_windows();
    log("Marcas de registro aplicadas (com backup para restaurar).".into());
    // shortcuts
    criar_atalhos(&destino, modo);
    log("Atalhos criados (Área de Trabalho e Menu Iniciar).".into());
    log(format!("Instalação {} concluída.", if ok { "com sucesso" } else { "com avisos" }));
    ok
}

fn arquivos_do_modo(origem: &Path, modo: Modo) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let push_if = |v: &mut Vec<PathBuf>, nome: &str| {
        let p = origem.join(nome);
        if p.is_file() {
            v.push(p);
        }
    };
    if modo.tem_shell() {
        push_if(&mut v, nomes::SHELL_EXE);
        push_if(&mut v, nomes::SETUP_EXE);
    }
    if modo.tem_titulos() {
        push_if(&mut v, nomes::TITLEBAR_DLL64);
        push_if(&mut v, nomes::TITLEBAR_DLL32);
        push_if(&mut v, nomes::HOOK_LOADER64);
        push_if(&mut v, nomes::HOOK_LOADER32);
    }
    if modo.tem_apps() {
        for nome in [
            nomes::FINDER_EXE,
            nomes::SETTINGS_EXE,
            nomes::CALC_EXE,
            nomes::NOTES_EXE,
            nomes::TERMINAL_EXE,
            nomes::ACTIVITY_EXE,
            nomes::CLOCK_EXE,
            nomes::CALENDAR_EXE,
            nomes::WEATHER_EXE,
            nomes::PHOTOS_EXE,
            nomes::PREVIEW_EXE,
            nomes::TEXTEDIT_EXE,
            nomes::MUSIC_EXE,
            nomes::REMINDERS_EXE,
            nomes::CONTACTS_EXE,
            nomes::APPSTORE_EXE,
            nomes::FORCEQUIT_EXE,
            nomes::SCREENSHOT_EXE,
            nomes::MAPS_EXE,
            nomes::SAFARI_EXE,
        ] {
            push_if(&mut v, nome);
        }
    }
    // always carry the setup itself for updates/uninstall
    push_if(&mut v, nomes::SETUP_EXE);
    v.sort();
    v.dedup();
    // fallback: if we found nothing tagged, copy every exe/dll we ship
    if v.is_empty() {
        if let Ok(rd) = std::fs::read_dir(origem) {
            for e in rd.flatten() {
                let p = e.path();
                let ext = p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                if ext == "exe" || ext == "dll" {
                    v.push(p);
                }
            }
        }
    }
    v
}

fn copiar_pasta(de: &Path, para: &Path) -> bool {
    if std::fs::create_dir_all(para).is_err() {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(de) else { return false };
    let mut ok = true;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            ok &= copiar_pasta(&p, &para.join(e.file_name()));
        } else {
            ok &= std::fs::copy(&p, para.join(e.file_name())).is_ok();
        }
    }
    ok
}

/// Shortcuts via WScript.Shell (PowerShell) — reliable and dependency-free.
fn criar_atalhos(destino: &Path, modo: Modo) {
    let mut script = String::from("$ws = New-Object -ComObject WScript.Shell\n");
    let alvo = destino.join(nomes::SHELL_EXE).to_string_lossy().replace('\'', "''");
    let desktop = std::env::var("USERPROFILE").map(|u| format!("{u}\\Desktop")).unwrap_or_else(|_| ".".into());
    if modo.tem_shell() {
        script.push_str(&format!("$s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Save()\n",
            desktop.replace('\\', "\\\\").replace('\'', "''") + "\\\\LarpMac.lnk", alvo, destino.to_string_lossy().replace('\\', "\\\\").replace('\'', "''")));
    }
    let menu = std::env::var("APPDATA").map(|u| format!("{u}\\Microsoft\\Windows\\Start Menu\\Programs\\LarpMac")).unwrap_or_else(|_| ".".into());
    script.push_str(&format!("New-Item -ItemType Directory -Force -Path '{}' | Out-Null\n", menu.replace('\\', "\\\\").replace('\'', "''")));
    let apps: &[(&str, &str, &str)] = &[
        ("Finder", nomes::FINDER_EXE, ""),
        ("Ajustes do Sistema", nomes::SETTINGS_EXE, ""),
        ("Terminal", nomes::TERMINAL_EXE, ""),
        ("Calculadora", nomes::CALC_EXE, ""),
        ("Notas", nomes::NOTES_EXE, ""),
        ("Monitor de Atividade", nomes::ACTIVITY_EXE, ""),
        ("Relógio", nomes::CLOCK_EXE, ""),
        ("Calendário", nomes::CALENDAR_EXE, ""),
        ("Tempo", nomes::WEATHER_EXE, ""),
        ("Fotos", nomes::PHOTOS_EXE, ""),
        ("Preview", nomes::PREVIEW_EXE, ""),
        ("TextEdit", nomes::TEXTEDIT_EXE, ""),
        ("Música", nomes::MUSIC_EXE, ""),
        ("Lembretes", nomes::REMINDERS_EXE, ""),
        ("Contatos", nomes::CONTACTS_EXE, ""),
        ("App Store", nomes::APPSTORE_EXE, ""),
        ("Forçar Saída", nomes::FORCEQUIT_EXE, ""),
        ("Captura de Tela", nomes::SCREENSHOT_EXE, ""),
        ("Mapas", nomes::MAPS_EXE, ""),
        ("Safari", nomes::SAFARI_EXE, ""),
    ];
    if modo.tem_apps() {
        for (rot, exe, _) in apps {
            let alvo_apps = destino.join(exe).to_string_lossy().replace('\\', "\\\\").replace('\'', "''");
            script.push_str(&format!("$s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Save()\n",
                menu.replace('\\', "\\\\").replace('\'', "''") + &format!("\\\\{rot}.lnk"), alvo_apps, destino.to_string_lossy().replace('\\', "\\\\").replace('\'', "''")));
        }
    }
    let tmp = std::env::temp_dir().join("larpmac_atalhos.ps1");
    let _ = std::fs::write(&tmp, script);
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &tmp.to_string_lossy()])
        .spawn();
}

fn encerrar(exe: &str) {
    for p in larpmac_comum::win::processos::processos() {
        if p.nome.eq_ignore_ascii_case(exe) {
            let _ = larpmac_comum::win::processos::encerrar_pid(p.pid);
        }
    }
}

pub fn desinstalar(log: &mut dyn FnMut(String)) {
    log("Encerrando o LarpMac…".into());
    encerrar(nomes::SHELL_EXE);
    encerrar(nomes::FINDER_EXE);
    encerrar(nomes::SETTINGS_EXE);
    std::thread::sleep(std::time::Duration::from_millis(600));
    let mut aj = Ajustes::carregar();
    let _ = registro::aplicar(&mut aj, &registro::lista_esconder(), false);
    let _ = registro::aplicar(&mut aj, &registro::lista_crash(), false);
    registro::restaurar_finder_padrao(&dir_dados());
    registro::restaurar_shell_winlogon(&mut aj);
    registro::restaurar_ms_settings();
    aj.esconder_telas_windows = false;
    aj.crash_mac = false;
    aj.finder_padrao = false;
    aj.substituir_shell = false;
    aj.redirecionar_ms_settings = false;
    let _ = aj.salvar();
    registro::avisar_windows();
    log("Windows restaurado ao estado anterior.".into());
    // remove shortcuts
    remover_atalhos();
    // remove installed files (keep %LOCALAPPDATA%\LarpMac settings/backups)
    let destino = destino_instalacao();
    if destino.is_dir() {
        let _ = std::fs::remove_dir_all(&destino);
        log(format!("Removido: {}", destino.display()));
    }
    // bring Explorer back immediately
    let _ = std::process::Command::new("explorer.exe").spawn();
    log("Desinstalação concluída. O Explorer foi reiniciado.".into());
}

fn remover_atalhos() {
    if let Ok(u) = std::env::var("USERPROFILE") {
        let _ = std::fs::remove_file(Path::new(&u).join("Desktop\\LarpMac.lnk"));
    }
    if let Ok(a) = std::env::var("APPDATA") {
        let dir = PathBuf::from(a).join("Microsoft\\Windows\\Start Menu\\Programs\\LarpMac");
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn caixa(texto: &str, titulo: &str) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            windows::core::PCWSTR(texto.encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            windows::core::PCWSTR(titulo.encode_utf16().chain([0]).collect::<Vec<u16>>().as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MB_OK | windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
        );
    }
}

fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--desinstalar") {
        let mut linhas: Vec<String> = Vec::new();
        let mut log = |s: String| linhas.push(s);
        desinstalar(&mut log);
        let texto = linhas.join("\n");
        caixa(&texto, "Desinstalar o LarpMac");
        return;
    }
    if args.iter().any(|a| a == "--instalar") {
        let mut log = |s: String| eprintln!("{s}");
        let ok = instalar(Modo::Completo, true, false, true, &mut log);
        if ok {
            let shell = destino_instalacao().join(nomes::SHELL_EXE);
            let _ = std::process::Command::new(shell).spawn();
        }
        return;
    }
    let app = App::novo();
    std::process::exit(rodar("Instalar o LarpMac", "LarpMacSetup", 720.0, 730.0, app));
}
